//! Disk retention across a lease change (D265 H1 to H7, H16 and D266 P2, P6).
//! A fake driver has no AWS inventory. The tests read the file again after
//! each change, just as a later stop would.

use super::sign_in::{boxed, seeded};
use super::*;
use agentspace_hosts::lease_key;
use agentspace_state::{Ends, ends, ends_before_run};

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

fn terms(env: &Env, new: bool) {
    let term = if new { r#","disks_end":true"# } else { "" };
    std::fs::create_dir_all(env.state_dir()).unwrap();
    std::fs::write(
        env.state_dir().join("projects.json"),
        format!(r#"{{"version":0,"projects":[{{"name":"demo","approved":"2026-12-01"{term}}}]}}"#),
    )
    .unwrap();
}

fn ready(id: &str) -> Record {
    let mut lease = record(id, "ready", Some("fake"));
    lease.disks_end = true;
    lease
}

fn run(env: &Env, args: &[&str], now: i64, fake: Fake) -> Outcome {
    wait::run_waiting_on(
        &Rc::new(Cell::new(now)),
        env,
        args,
        &boxed(fake),
        &[ID_B],
        &[],
    )
    .out
}

#[track_caller]
fn success(out: &Outcome) -> Value {
    assert_eq!(out.exit_code, 0);
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    for private in ["disks_end", "retain", "silent", "continues"] {
        assert!(doc.get(private).is_none());
    }
    doc
}

#[track_caller]
fn release(env: &Env, id: &str, flags: &[&str], now: i64) -> String {
    let args = [&["lease", "release", id][..], flags].concat();
    let out = run(env, &args, now, Fake::new("fake", &Log::default()));
    assert!(success(&out)["state"] == "released");
    env.talk.take()
}

fn due(end: i64, names: &[&str]) -> Ends {
    Ends::Due {
        end,
        keep: names.iter().copied().map(String::from).collect(),
    }
}

#[test]
fn interrupted_release_commits_all_kept_names_before_cleanup() {
    let env = home(vec![ready(ID_A)]);
    let log = Log::default();
    let mut fake = Fake::new("fake", &log);
    // The process boundary in execute_in catches the cut. A write that
    // follows the driver's return, even on a driver error, is too late.
    fake.on_release = Box::new(|| panic!("Interrupted during cleanup"));
    let before_cleanup = Rc::new(Cell::new(false));
    let said = before_cleanup.clone();
    let calls = log.clone();
    *env.talk.on_say.borrow_mut() = Some(Box::new(move || {
        said.set(!calls.borrow().iter().any(|s| s.starts_with("release ")));
    }));
    let out = run(
        &env,
        &[
            "lease",
            "release",
            ID_A,
            "--retain-data-dir",
            "maple-source",
            "--retain-data-dir=apple-tree",
        ],
        NOW,
        fake,
    );
    assert_eq!(out.exit_code, 1);
    assert!(log.borrow().iter().any(|s| s.starts_with("release ")));
    assert!(before_cleanup.get());
    assert!(env.talk.take().contains("AWS"));
    let saved = env.records();
    assert!(saved[0].state == "released");
    assert_eq!(
        ends(&saved, &lease_key(&saved[0]), NOW),
        due(NOW, &["apple-tree", "maple-source"])
    );
    release(&env, ID_A, &[], NOW + 1);
    assert!(env.records() == saved);
}

#[test]
fn resize_never_leaves_an_end_before_the_replacement_takes_over() {
    for new in [true, false] {
        let mut old = ready(ID_A);
        old.disks_end = new;
        let key = lease_key(&old);
        let env = home(vec![old]);
        // A resize inherits the original terms even after a project change.
        terms(&env, !new);
        let mut fake = Fake::new("fake", &Log::default());
        fake.placed = Placed::Pending;
        let out = run(&env, &["lease", "resize", ID_A, "--size", "l"], NOW, fake);
        assert!(success(&out)["state"] == "pending");
        let saved = env.records();
        assert_eq!(saved.len(), 2);
        assert!(saved[0].state == "released");
        assert_eq!(saved[0].released_at.as_ref(), Some(&saved[1].created_at));
        assert_eq!(saved[1].disks_end, new);
        assert_eq!(ends_before_run(&saved, &key, NOW + 1), Ends::Live);
        if new {
            release(&env, ID_B, &["--retain-data-dir", "maple-source"], NOW + 2);
        } else {
            assert!(out.stderr.is_empty() && env.talk.take().is_empty());
            assert!(release(&env, ID_B, &[], NOW + 2).is_empty());
        }
        let expected = if new {
            due(NOW + 2, &["maple-source"])
        } else {
            Ends::Never
        };
        assert_eq!(ends(&env.records(), &key, NOW + 2), expected);
        assert!(saved[1].id == ID_B && saved[1].continues.as_deref() == Some(ID_A));
    }
}

#[test]
fn overlapping_releases_keep_the_union() {
    let env = home(vec![ready(ID_A), ready(ID_B)]);
    let key = lease_key(&env.records()[0]);
    let message = release(&env, ID_A, &["--retain-data-dir", "maple-source"], NOW);
    assert!(message.contains("live lease"));
    assert_eq!(ends(&env.records(), &key, NOW), Ends::Live);
    release(&env, ID_B, &["--retain-data-dir", "apple-tree"], NOW + 5);
    assert_eq!(
        ends(&env.records(), &key, NOW + 5),
        due(NOW + 5, &["apple-tree", "maple-source"])
    );
}

#[test]
fn an_explicit_release_replaces_silence_only_before_expiry() {
    let expiry = NOW + 3000;
    for when in [expiry - 1, expiry, expiry + 1] {
        let env = home(vec![ready(ID_A)]);
        let key = lease_key(&env.records()[0]);
        release(&env, ID_A, &["--silent-hour"], NOW);
        let silent = env.records();
        assert!(silent[0].silent && silent[0].retain.is_empty());
        assert_eq!(ends(&silent, &key, NOW), Ends::At(expiry));
        assert_eq!(ends(&silent, &key, expiry), due(expiry, &[]));
        let message = release(&env, ID_A, &["--retain-data-dir", "maple-source"], when);
        if when < expiry {
            assert!(!env.records()[0].silent);
            assert_eq!(
                ends(&env.records(), &key, when),
                due(when, &["maple-source"])
            );
        } else {
            assert!(message.contains("end"));
            assert!(env.records() == silent);
        }
    }
}

#[test]
fn windows_retains_drive_letters_only() {
    for name in ["D", "d", "D:"] {
        let mut lease = ready(ID_A);
        lease.platform = "windows/amd64".into();
        lease.profile = "agent-windows".into();
        lease.size = "l".into();
        let env = home(vec![lease]);
        release(&env, ID_A, &["--retain-data-dir", name], NOW);
        assert!(env.records()[0].retain == ["D"]);
    }
}

#[test]
fn invalid_release_options_leave_the_lease_and_the_driver_alone() {
    let env = home(vec![ready(ID_A)]);
    let before = env.records();
    for args in [
        &[
            "--asked-by",
            "demo",
            "lease",
            "release",
            ID_A,
            "--silent-hour",
        ][..],
        &[
            "lease",
            "release",
            ID_A,
            "--silent-hour",
            "--retain-data-dir",
            "maple-source",
        ],
        &["lease", "release", ID_A, "--silent-hour=yes"],
        &["lease", "release", ID_A, "--silent-hour", "--silent-hour"],
        &["lease", "release", ID_A, "--retain-data-dir"],
        &["lease", "release", ID_A, "--retain-data-dir", "D:"],
        &[
            "lease",
            "release",
            ID_A,
            "--retain-data-dir",
            "maple/source",
        ],
        &[
            "lease",
            "release",
            ID_A,
            "--retain-data-dir",
            "maple-source",
            "--retain-data-dir=",
        ],
        &["lease", "touch", ID_A, "--silent-hour"],
        &["lease", "renew", ID_A, "--retain-data-dir", "maple-source"],
    ] {
        let log = Log::default();
        let out = run(&env, args, NOW, Fake::new("fake", &log));
        if args[0] == "--asked-by" {
            assert_eq!(out.exit_code, 3);
            assert!(err(&out)["code"] == "not_allowed");
        } else {
            assert_eq!(out.exit_code, 2);
        }
        assert!(out.stdout.is_empty());
        assert!(log.borrow().is_empty());
        assert!(env.records() == before);
    }
}

#[track_caller]
fn notice(out: &Outcome, expiry: Option<i64>) {
    let text = std::str::from_utf8(&out.stderr).unwrap();
    assert_eq!(text.lines().count(), 1);
    assert!(text.contains("--retain-data-dir"));
    if let Some(at) = expiry {
        assert!(text.contains(&agentspace_zone::local_clock_time_or_utc(at)));
    } else {
        assert!(text.contains("ready"));
    }
}

// The v3 output of these commands at main, independent of the state writer.
fn expected(state: &str, ttl: i64) -> String {
    let created = format_time(NOW);
    let expires = format_time(NOW + ttl);
    let tail = match state {
        "ready" => format!(
            r#""ssh":{{"host_alias":"agentspace-demo-{}","user":"ubuntu"}}"#,
            &ID_B[..8]
        ),
        "released" => format!(r#""released_at":"{created}""#),
        _ => unreachable!(),
    };
    format!(
        "{{\"id\":\"{ID_B}\",\"project\":\"demo\",\"host\":\"architect\",\"state\":\"{state}\",\
        \"platform\":\"linux/arm64\",\"profile\":\"agent-linux\",\"size\":\"m\",\"ttl_seconds\":{ttl},\
        \"created_at\":\"{created}\",\"expires_at\":\"{expires}\",{tail}}}\n"
    )
}

#[test]
fn only_new_leases_add_notices_and_neither_changes_the_document() {
    for new in [false, true] {
        let mut env = home(vec![]);
        let _ssh = env.quiet_ssh();
        terms(&env, new);
        let drivers = boxed(Fake::new("fake", &Log::default()));
        let made = env.run(&create(&["--ttl", "1h"]), &drivers, &[ID_B]);
        assert_eq!(env.records()[0].disks_end, new);
        assert!(
            env.talk.take()
                == "That request is parsed as CPU: 4, mem: 8 GiB, OS: linux, arch: arm64, GPU: none. Host architect of demo is new, and is made for this lease.\n"
        );
        // Project changes cannot change the terms of the lease now held.
        terms(&env, !new);
        let renewed = env.run(&["lease", "renew", ID_B, "--ttl", "2h"], &drivers, &[]);
        let touched = env.run(&["lease", "touch", ID_B], &drivers, &[]);
        for (out, seconds) in [(made, 3600), (renewed, 7200), (touched, 7200)] {
            assert_eq!(out.exit_code, 0);
            assert!(out.stdout == expected("ready", seconds).as_bytes());
            if new {
                notice(&out, Some(NOW + seconds));
            } else {
                assert!(out.stderr.is_empty());
            }
        }
        assert!(env.talk.take().is_empty());
        let out = env.run(&["lease", "release", ID_B], &drivers, &[]);
        assert_eq!(out.exit_code, 0);
        assert!(out.stdout == expected("released", 7200).as_bytes());
        assert!(out.stderr.is_empty());
        assert_eq!(env.talk.take().is_empty(), !new);
        assert_eq!(env.records()[0].disks_end, new);
    }
}

#[test]
fn pending_creation_and_touch_say_to_keep_disks_without_inventing_an_expiry() {
    let env = home(vec![]);
    terms(&env, true);
    let mut fake = Fake::new("fake", &Log::default());
    fake.placed = Placed::Pending;
    let drivers = boxed(fake);
    for out in [
        env.run(&create(&[]), &drivers, &[ID_B]),
        env.run(&["lease", "touch", ID_B], &drivers, &[]),
    ] {
        assert!(success(&out)["state"] == "pending");
        notice(&out, None);
    }
    assert!(env.records()[0].disks_end);
    release(&env, ID_B, &[], NOW + 1);
    let saved = env.records();
    assert_eq!(ends(&saved, &lease_key(&saved[0]), NOW + 1), Ends::Never);
}

#[test]
fn create_wait_uses_the_expiry_of_the_lease_that_became_ready() {
    let env = home(vec![]);
    terms(&env, true);
    let mut fake = Fake::new("fake", &Log::default());
    fake.placed = Placed::Pending;
    let dir = env.state_dir();
    fake.on_check = Box::new(move || {
        let mut file = agentspace_state::read(&dir).unwrap();
        let lease = &mut file.leases[0];
        let promoted = ready(ID_B);
        lease.state = promoted.state;
        lease.expires_at = promoted.expires_at;
        lease.ssh = promoted.ssh;
        std::fs::write(dir.join("leases.json"), serialize(&file).unwrap()).unwrap();
    });
    let out = run(&env, &create(&["--wait"]), NOW, fake);
    assert!(success(&out)["state"] == "ready");
    notice(&out, Some(NOW + 3000));
}

#[test]
fn a_failed_sign_in_during_create_wait_is_no_choice_to_discard_the_disks() {
    let env = home(vec![]);
    terms(&env, true);
    let mut fake = Fake::new("fake", &Log::default());
    fake.placed = Placed::Pending;
    let dir = env.state_dir();
    let first = Cell::new(true);
    // A provisioner promotes the lease during the second sign-in check.
    fake.on_sign_in = Box::new(move || {
        if first.replace(false) {
            return SignIn::Works;
        }
        let mut file = agentspace_state::read(&dir).unwrap();
        let lease = &mut file.leases[0];
        let promoted = ready(ID_B);
        lease.state = promoted.state;
        lease.expires_at = promoted.expires_at;
        lease.ssh = promoted.ssh;
        std::fs::write(dir.join("leases.json"), serialize(&file).unwrap()).unwrap();
        SignIn::Expired
    });
    let out = run(&env, &create(&["--wait"]), NOW, fake);
    assert_eq!(out.exit_code, 1);
    assert!(err(&out)["code"] == "sign_in_expired");
    let saved = env.records();
    assert!(saved[0].state == "released" && saved[0].silent);
    assert_eq!(
        ends(&saved, &lease_key(&saved[0]), NOW + 20),
        Ends::At(NOW + 3000)
    );
}

/// The clock returns a different second before the decisive lock. It never
/// waits, so this also catches a read made immediately before acquiring it.
#[test]
fn creation_release_and_both_sides_of_resize_use_the_locked_clock() {
    let env = home(vec![]);
    terms(&env, true);
    let dir = env.state_dir();
    let clock = || {
        let file = match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("leases.lock"))
        {
            Ok(file) => file,
            // Windows holds the lock by denying other opens. On Unix the
            // open succeeds and the nonblocking lock below detects it.
            #[cfg(windows)]
            Err(e) if matches!(e.raw_os_error(), Some(32 | 33)) => return NOW,
            Err(_) => panic!("Cannot open the lease lock"),
        };
        match file.try_lock() {
            Ok(()) => NOW - 100,
            Err(std::fs::TryLockError::WouldBlock) => NOW,
            Err(std::fs::TryLockError::Error(_)) => panic!("Cannot check the lease lock"),
        }
    };
    assert_eq!(clock(), NOW - 100);
    {
        let _guard = agentspace_state::lock(&dir).unwrap();
        assert_eq!(clock(), NOW);
    }
    let run = |line: &[&str], id: &str, pending: bool| {
        let mut fake = Fake::new("fake", &Log::default());
        if pending {
            fake.placed = Placed::Pending;
        }
        let args: Vec<_> = line.iter().map(OsString::from).collect();
        let world = World {
            var: &|name| env.vars.get(name).cloned(),
            cwd: Some(env.dir.path()),
            own_exe: &env.own_exe,
            now: &clock,
            sleep: &|_| {},
            reach_bound: env.reach_bound,
            new_id: &|| id.to_owned(),
            drivers: &boxed(fake),
            token: &crate::commands::NoTokenStep,
            talk: &env.talk,
        };
        success(&execute_in(&args, &world))
    };
    let at = format_time(NOW);
    assert!(run(&create(&[]), ID_A, false)["state"] == "ready");
    assert_eq!(env.records()[0].created_at, at);
    assert!(run(&["lease", "resize", ID_A, "--size", "l"], ID_B, true)["state"] == "pending");
    let saved = env.records();
    assert_eq!(saved[0].released_at.as_ref(), Some(&at));
    assert_eq!(saved[1].created_at, at);
    assert!(run(&["lease", "release", ID_B], ID_A, false)["state"] == "released");
    assert_eq!(env.records()[1].released_at.as_ref(), Some(&at));
}

#[test]
fn a_typo_on_either_set_of_terms_leaves_the_record_and_lists_only_this_host() {
    use agentspace_hosts::{Host, HostKey, HostState, Hosts};
    use serde_json::json;
    for new in [false, true] {
        let mut lease = ready(ID_A);
        lease.driver = Some("ec2".into());
        lease.disks_end = new;
        let mut env = home(vec![lease]);
        let root = env.dir.path();
        let mut host = Host::new(&HostKey::linux_arm64("demo"), HostState::Ready);
        host.instance_id = Some(format!("i-{:017x}", 1));
        agentspace_hosts::write(
            root,
            &Hosts { hosts: vec![host] },
            &agentspace_hosts::lock(root).unwrap(),
        )
        .unwrap();
        let aws_dir = root.join("inventory");
        let aws = aws_stand_in::AwsStandIn::works(&aws_dir);
        env.vars.insert(AWS_VAR.to_owned(), aws.value());
        let disk = |name: &str, gib: u64| {
            json!({
                "Size": gib, "State": "in-use", "Tags": [
                    {"Key":"agentspace-project","Value":"demo"},
                    {"Key":"agentspace-platform","Value":"linux/arm64"},
                    {"Key":"agentspace-name","Value":name}
                ]
            })
        };
        let mut other = disk("other-files", 128);
        other["Tags"]
            .as_array_mut()
            .unwrap()
            .push(json!({"Key":"agentspace-host","Value":"sibling"}));
        let reply = json!({
            "Volumes":[disk("build-files", 32), disk("maple-source", 64), other],
            "Snapshots":[]
        });
        std::fs::write(aws_dir.join("inventory.json"), reply.to_string()).unwrap();
        let log = Log::default();
        let drivers = boxed(Fake::new("ec2", &log));
        let ask = |name: &str| {
            env.run(
                &["lease", "release", ID_A, "--retain-data-dir", name],
                &drivers,
                &[],
            )
        };
        let before = env.records();
        let refused = ask("other-files");
        assert_eq!(refused.exit_code, 2);
        let problem = err(&refused);
        assert!(problem["field"] == "retain-data-dir" && problem["code"] == "invalid_value");
        let text = problem["message"].as_str().unwrap();
        assert!(text.contains("maple-source") && text.contains("build-files"));
        assert!(env.records() == before && log.borrow().is_empty());
        assert!(env.talk.take().is_empty());
        assert!(success(&ask("maple-source"))["state"] == "released");
        assert_eq!(aws.starts(), 4);
        assert!(env.records()[0].retain == ["maple-source"]);
        let message = env.talk.take();
        assert!(!message.contains("other-files"));
        if new {
            assert!(message.contains("Keep maple-source (64 GiB)"));
            assert!(message.contains("Delete build-files (32 GiB)"));
        } else {
            assert!(message.contains("All data disks stay"));
        }
    }
}

#[test]
fn forwarded_lookup_still_precedes_the_lock() {
    let env = home(vec![record(ID_A, "ready", Some("fake"))]);
    std::fs::create_dir(env.state_dir().join("leases.lock")).unwrap();
    for id in [ID_A, ID_B] {
        let out = run(
            &env,
            &["--asked-by", "elsewhere", "lease", "release", id],
            NOW,
            Fake::new("fake", &Log::default()),
        );
        assert_eq!(out.exit_code, 3);
        assert!(err(&out)["code"] == "not_found");
    }
}

#[test]
fn a_clock_step_at_creation_cannot_split_an_overlap() {
    for new in [true, false] {
        let mut a = ready(ID_A);
        a.created_at = format_time(NOW - 2);
        let env = home(vec![a]);
        terms(&env, new);
        let key = lease_key(&env.records()[0]);
        let out = run(
            &env,
            &create(&[]),
            NOW - 6,
            Fake::new("fake", &Log::default()),
        );
        assert!(success(&out)["state"] == "ready");
        assert!(env.records().iter().all(|r| !r.disks_end));
        assert!(out.stderr.is_empty() && env.talk.take().contains("clock went back"));
        release(&env, ID_B, &["--retain-data-dir", "maple-source"], NOW - 4);
        release(&env, ID_A, &[], NOW + 1);
        assert_eq!(ends(&env.records(), &key, NOW + 3), Ends::Never);
    }
}

#[test]
fn a_clock_step_at_release_cannot_split_an_overlap() {
    for new in [true, false] {
        let mut a = ready(ID_A);
        a.disks_end = new;
        let env = home(vec![a]);
        terms(&env, true);
        let key = lease_key(&env.records()[0]);
        let out = run(&env, &create(&[]), NOW, Fake::new("fake", &Log::default()));
        assert!(success(&out)["state"] == "ready");
        env.talk.take();
        let message = release(&env, ID_A, &["--retain-data-dir", "maple-source"], NOW - 2);
        assert!(env.records().iter().all(|r| !r.disks_end));
        assert!(message.contains("clock went back"));
        release(&env, ID_B, &[], NOW + 5);
        assert_eq!(ends(&env.records(), &key, NOW + 7), Ends::Never);
    }
}

#[test]
fn a_resize_before_a_sibling_release_protects_both_sides_only_on_this_host() {
    let mut prior = record(ID_B, "released", Some("fake"));
    prior.disks_end = true;
    prior.released_at = Some(format_time(NOW + 5));
    for same in [true, false] {
        let mut other = prior.clone();
        if !same {
            other.host = Some("a-sibling".into());
        }
        let env = home(vec![ready(ID_A), other]);
        let mut fake = Fake::new("fake", &Log::default());
        fake.placed = Placed::Pending;
        let out = wait::run_waiting_on(
            &Rc::new(Cell::new(NOW)),
            &env,
            &["lease", "resize", ID_A, "--size", "l"],
            &boxed(fake),
            &[&format!("cccccccc-cccc-4ccc-8ccc-{:012x}", 3)],
            &[],
        )
        .out;
        assert!(success(&out)["state"] == "pending");
        let saved = env.records();
        assert_eq!(env.talk.take().contains("clock went back"), same);
        assert_eq!(saved[0].disks_end, !same);
        assert_eq!(saved[2].disks_end, !same);
    }
}

#[test]
fn pending_keep_names_the_lease_that_can_still_keep_the_disks() {
    for silent in [false, true] {
        let mut waiting = record(ID_B, "pending", Some("fake"));
        waiting.disks_end = true;
        let env = home(vec![ready(ID_A), waiting]);
        if silent {
            release(&env, ID_A, &["--silent-hour"], NOW);
        }
        let message = release(&env, ID_B, &["--retain-data-dir", "maple-source"], NOW + 1);
        assert!(message.contains("held no disks") && message.contains(ID_A));
        assert!(message.contains("--retain-data-dir"));
        assert!(message.contains(&super::super::disk_notice::local_time(NOW + 3000)));
        assert!(env.records()[1].retain.is_empty());
        release(&env, ID_A, &["--retain-data-dir", "maple-source"], NOW + 2);
        let saved = env.records();
        assert_eq!(
            ends(&saved, &lease_key(&saved[0]), NOW + 4),
            due(NOW + 2, &["maple-source"])
        );
    }
}

#[test]
fn a_clock_step_before_the_original_creation_does_not_corrupt_later_holds() {
    for resize in [false, true] {
        let mut original = ready(ID_A);
        original.created_at = format_time(NOW);
        let env = home(vec![original]);
        if resize {
            let mut fake = Fake::new("fake", &Log::default());
            fake.placed = Placed::Pending;
            let out = run(
                &env,
                &["lease", "resize", ID_A, "--size", "l"],
                NOW - 5,
                fake,
            );
            assert!(success(&out)["state"] == "pending");
            let saved = env.records();
            assert_eq!(saved[1].created_at, format_time(NOW));
            assert_eq!(saved[0].released_at.as_ref(), Some(&saved[1].created_at));
            assert!(!saved[0].disks_end && !saved[1].disks_end);
        } else {
            release(&env, ID_A, &[], NOW - 5);
            let saved = env.records();
            assert_eq!(saved[0].released_at.as_ref(), Some(&saved[0].created_at));
            assert!(!saved[0].disks_end);
            terms(&env, true);
            let out = run(
                &env,
                &create(&[]),
                NOW + 2,
                Fake::new("fake", &Log::default()),
            );
            assert!(success(&out)["state"] == "ready");
            release(&env, ID_B, &[], NOW + 5);
            assert_eq!(
                ends(&env.records(), &lease_key(&saved[0]), NOW + 7),
                due(NOW + 5, &[])
            );
        }
    }
}

#[test]
fn a_clock_step_cannot_lose_a_keep_to_a_sibling_already_released() {
    let env = home(vec![ready(ID_A)]);
    terms(&env, true);
    let key = lease_key(&env.records()[0]);
    let out = run(&env, &create(&[]), NOW, Fake::new("fake", &Log::default()));
    assert!(success(&out)["state"] == "ready");
    env.talk.take();
    release(&env, ID_B, &[], NOW + 1);
    release(&env, ID_A, &["--retain-data-dir", "maple-source"], NOW - 2);
    let saved = env.records();
    assert!(saved[0].retain == ["maple-source"]);
    assert_eq!(ends(&saved, &key, NOW + 3), Ends::Never);
}
