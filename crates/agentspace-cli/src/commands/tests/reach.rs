//! What a `touch` and a `renew` do to reach the lease's host, against stand-ins for ssh in
//! throwaway folders (lease-api.md, `agentspace lease touch` and `agentspace lease renew`;
//! docs/state.md, What a recorded touch adds; D171 G4, D172 K6 and K7; E1.08-T01-S02, #0469; D206
//! W4a, E1.15-T02-S03, #0555; D252 A14, E1.20-T01-S07, #0684).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. Each test names the plant of
//! `conformance/lease-cli/plants/patches` it MUST fail on, as `(plant <tag>)`, or says that no plant
//! is named for it. The built program's half, the environment its ssh gets, is tests/lease_reach.rs.

use super::*;

// The stand-in itself, shown to see a start before its silence is believed (K7).

/// Every world here names a tripwire in its own folder, which counts each start and fails the test
/// that made one. (no plant: the isolation's own proof)
#[test]
fn a_world_names_a_tripwire_that_counts_its_starts_and_fails_its_test() {
    let env = Env::new();
    assert_eq!(env.vars.get(SSH_VAR), Some(&env.tripwire.value()));
    assert!(Path::new(&env.tripwire.value()).starts_with(env.dir.path()));
    assert_eq!(env.tripwire.starts(), 0);

    let folder = env.ssh_folder();
    let tripwire = Tripwire::new(&folder);
    let mut codes = Vec::new();
    for _ in 0..2 {
        let status = std::process::Command::new(tripwire.value())
            .args(["-o", "BatchMode=yes", "some-alias"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        codes.push(status.code());
    }
    assert_eq!(codes, [Some(97), Some(97)], "It exits non-zero");
    assert_eq!(tripwire.starts(), 2);
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(tripwire)));
    assert!(
        failed.is_err(),
        "A tripwire that was started fails its test"
    );
}

/// A quiet stand-in records the start and its arguments, and exits 0, and leaves the world's
/// tripwire alone. (no plant: the isolation's own proof)
#[test]
fn a_quiet_stand_in_records_what_it_was_given_and_exits_0() {
    let mut env = Env::new();
    let ssh = env.quiet_ssh();
    assert_eq!(env.vars.get(SSH_VAR), Some(&ssh.value()));
    let out = std::process::Command::new(ssh.value())
        .args(["-o", "BatchMode=yes", "some-alias", "true"])
        .env("AGENTSPACE_NO_PROOF", "1")
        .env_remove("AGENTSPACE_NESTED")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(ssh.starts(), 1);
    assert_eq!(ssh.args(), ["-o", "BatchMode=yes", "some-alias", "true"]);
    let defined = ssh.defined();
    assert!(defined.iter().any(|n| n == "AGENTSPACE_NO_PROOF"));
    assert!(defined.iter().all(|n| n != "AGENTSPACE_NESTED"));
    for (stream, said) in [(&out.stdout, 0), (&out.stderr, 1)] {
        assert!(String::from_utf8_lossy(stream).contains(ssh_stand_in::CHATTER[said]));
    }
    assert_eq!(env.tripwire.starts(), 0);
}

// What is reached, and how.

const SUBS: [&str; 2] = ["touch", "renew"];

/// The arguments the ssh MUST get for the lease [`ID_A`] of `demo` on a Linux host, all of them
/// and no others.
const ARGUMENTS: [&str; 6] = [
    "-o",
    "BatchMode=yes",
    "-o",
    "ClearAllForwardings=yes",
    "agentspace-demo-3f2a9c1e",
    "true",
];

/// The same on a `windows/amd64` host: the last one, one argument, runs the host's stamp program.
const WINDOWS_ARGUMENTS: [&str; 6] = [
    "-o",
    "BatchMode=yes",
    "-o",
    "ClearAllForwardings=yes",
    "agentspace-demo-3f2a9c1e",
    "C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -OutputFormat Text -File \
     C:/ProgramData/agentspace/bin/agentspace-touch.ps1",
];

/// The one warning line a host that cannot be reached gives.
fn warning(sub: &str, why: &str) -> String {
    format!(
        "agentspace lease {sub}: warning: The lease's host could not be reached: {why}. Its proof \
         of life is recorded on this machine only.\n"
    )
}

fn stderr_of(out: &Outcome) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// Runs `touch` or `renew` of [`ID_A`] with the fake driver.
fn command(env: &Env, sub: &str) -> Outcome {
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(Fake::new("fake", &Log::default()))];
    env.run(&["lease", sub, ID_A], &drivers, &[])
}

/// The lease [`ID_A`] in `state` on `platform`, with the profile and user that platform's lease has.
fn lease_on(platform: &str, state: &str) -> Record {
    let mut lease = record(ID_A, state, Some("fake"));
    lease.platform = platform.to_owned();
    if platform == "windows/amd64" {
        lease.profile = "agent-windows".to_owned();
        if let Some(ssh) = lease.ssh.as_mut() {
            ssh.user = "agent".to_owned();
        }
    }
    lease
}

/// A world with one ready lease, on a host of `platform`, and the tripwire still named.
fn with_a_ready_lease_on(platform: &str) -> Env {
    let env = Env::new();
    env.put(vec![lease_on(platform, "ready")]);
    env
}

/// The same on a `linux/arm64` host.
fn with_a_ready_lease() -> Env {
    with_a_ready_lease_on("linux/arm64")
}

/// What a command leaves when its host of `platform` is reached: its document, its exit code and
/// its records.
fn reached(sub: &str, platform: &str) -> (Vec<u8>, u8, Vec<Record>) {
    let mut env = with_a_ready_lease_on(platform);
    env.quiet_ssh();
    let out = command(&env, sub);
    assert_eq!(
        stderr_of(&out),
        "",
        "{sub}: a host that is reached is said nothing about"
    );
    (out.stdout, out.exit_code, env.records())
}

/// Asserts that a command whose host could not be reached gave exactly the one warning line, which
/// so holds no path, alias or ID and nothing the ssh wrote, and is in every other way the command
/// whose host was reached.
fn assert_warned(env: &Env, sub: &str, out: &Outcome, why: &str) {
    assert_eq!(stderr_of(out), warning(sub, why), "{sub}");
    let platform = env.records()[0].platform.clone();
    assert_eq!(
        (out.stdout.clone(), out.exit_code, env.records()),
        reached(sub, &platform),
        "{sub}: the document, the exit code and the records stay as they are"
    );
    assert_eq!(out.exit_code, 0);
}

/// A touch of a ready lease starts the ssh once, with exactly these arguments.
/// (plants rh1-touch-no-ssh, rh11-arguments and rh15-linux-gets-touch)
#[test]
fn a_touch_starts_one_ssh_with_exactly_these_arguments() {
    let mut env = with_a_ready_lease();
    let ssh = env.quiet_ssh();
    let out = command(&env, "touch");
    assert_eq!(doc(&out)["state"], "ready");
    assert_eq!(stderr_of(&out), "");
    assert_eq!(ssh.starts(), 1);
    assert_eq!(ssh.args(), ARGUMENTS);
}

/// A renew does the same. (plants rh2-renew-no-ssh, rh11-arguments and rh15-linux-gets-touch)
#[test]
fn a_renew_starts_one_ssh_with_exactly_these_arguments() {
    let mut env = with_a_ready_lease();
    let ssh = env.quiet_ssh();
    let out = command(&env, "renew");
    assert_eq!(doc(&out)["state"], "ready");
    assert_eq!(stderr_of(&out), "");
    assert_eq!(ssh.starts(), 1);
    assert_eq!(ssh.args(), ARGUMENTS);
}

/// A `linux/amd64` host is a Linux host too: the same arguments, by both commands.
/// (plants rh1-touch-no-ssh, rh2-renew-no-ssh, rh11-arguments and rh15-linux-gets-touch)
#[test]
fn a_lease_on_linux_amd64_is_reached_too() {
    for sub in SUBS {
        let mut env = with_a_ready_lease_on("linux/amd64");
        let ssh = env.quiet_ssh();
        assert_eq!(stderr_of(&command(&env, sub)), "", "{sub}");
        assert_eq!(ssh.starts(), 1, "{sub}");
        assert_eq!(ssh.args(), ARGUMENTS, "{sub}");
    }
}

/// A connection stamps nothing on a Windows host, so both commands run the host's stamp program
/// there, as one argument after the alias.
/// (plants rh13-windows-left, rh14-windows-true, rh1-touch-no-ssh, rh2-renew-no-ssh and
/// rh11-arguments)
#[test]
fn a_lease_on_windows_is_reached_by_the_hosts_stamp_program() {
    for sub in SUBS {
        let mut env = with_a_ready_lease_on("windows/amd64");
        let ssh = env.quiet_ssh();
        let out = command(&env, sub);
        assert_eq!(doc(&out)["state"], "ready", "{sub}");
        assert_eq!(stderr_of(&out), "", "{sub}");
        assert_eq!(ssh.starts(), 1, "{sub}");
        assert_eq!(ssh.args(), WINDOWS_ARGUMENTS, "{sub}");
    }
}

/// While the ssh runs, the lease state lock is free and the record is already written: another
/// thread takes the lock, reads the lease, and only then lets the ssh end. A command that still
/// held the lock would keep it from that thread until the stand-in gave up by itself, with exit 98,
/// which is a warning here.
fn lock_is_free_while_the_ssh_runs(sub: &str) {
    let mut env = with_a_ready_lease();
    let ssh = SshStandIn::holding(&env.ssh_folder());
    env.name_ssh(&ssh);
    let state = env.state_dir();
    let (out, (waited, touched)) = std::thread::scope(|scope| {
        let other = scope.spawn(|| {
            let waited = ssh.wait_until_waiting(std::time::Duration::from_secs(30));
            let touched = agentspace_state::lock(&state).ok().map(|_held| {
                let file = agentspace_state::read(&state).unwrap();
                file.leases[0].touched_at.clone()
            });
            ssh.let_go();
            (waited, touched)
        });
        let out = command(&env, sub);
        (out, other.join().unwrap())
    });
    assert!(waited, "{sub}: the ssh was started");
    assert_eq!(
        touched,
        Some(Some(format_time(NOW))),
        "{sub}: the lock was free, and the record written"
    );
    assert_eq!(
        stderr_of(&out),
        "",
        "{sub}: the ssh was let go by the thread that took the lock, and did not give up"
    );
    assert_eq!(out.exit_code, 0);
}

/// (plant rh3-lock-held)
#[test]
fn a_touch_frees_the_lock_before_it_starts_the_ssh() {
    lock_is_free_while_the_ssh_runs("touch");
}

/// (plant rh3-lock-held)
#[test]
fn a_renew_frees_the_lock_before_it_starts_the_ssh() {
    lock_is_free_while_the_ssh_runs("renew");
}

// A host that cannot be reached.

/// An ssh that exits non-zero is one warning line with its exit code, and fails nothing.
/// (plants rh6-no-warning and rh7-failure-fails)
#[test]
fn an_ssh_that_exits_255_is_one_warning_and_fails_nothing() {
    for sub in SUBS {
        let mut env = with_a_ready_lease();
        let ssh = SshStandIn::exiting(&env.ssh_folder(), 255);
        env.name_ssh(&ssh);
        let out = command(&env, sub);
        assert_eq!(ssh.starts(), 1, "{sub}: it is not tried again");
        assert_warned(&env, sub, &out, "ssh exited 255");
    }
}

/// A Windows host whose stamp program could not stamp exits 1, which the ssh exits with: one
/// warning line, and nothing fails.
/// (plants rh13-windows-left, rh6-no-warning and rh7-failure-fails)
#[test]
fn a_windows_stamp_that_fails_is_one_warning_and_fails_nothing() {
    for sub in SUBS {
        let mut env = with_a_ready_lease_on("windows/amd64");
        let ssh = SshStandIn::exiting(&env.ssh_folder(), 1);
        env.name_ssh(&ssh);
        let out = command(&env, sub);
        assert_eq!(ssh.starts(), 1, "{sub}: it is not tried again");
        assert_warned(&env, sub, &out, "ssh exited 1");
    }
}

/// An ssh that cannot be started is one warning line: a variable that names no file, a file the
/// system cannot start, and no ssh to be found at all, where the default's path is relative and
/// MUST NOT be looked for. (plant rh6-no-warning)
#[test]
fn an_ssh_that_cannot_be_started_is_one_warning_and_fails_nothing() {
    for sub in SUBS {
        let mut env = with_a_ready_lease();
        let missing = env.dir.path().join("no-such-ssh.exe");
        env.vars
            .insert(SSH_VAR.to_owned(), missing.into_os_string());
        let out = command(&env, sub);
        assert_warned(&env, sub, &out, "ssh could not be started");

        let mut env = with_a_ready_lease();
        let broken = env.dir.path().join("broken-ssh.exe");
        std::fs::write(&broken, "#!/no/such/interpreter\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&broken, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        env.vars.insert(SSH_VAR.to_owned(), broken.into_os_string());
        let out = command(&env, sub);
        assert_warned(&env, sub, &out, "ssh could not be started");

        let mut env = with_a_ready_lease();
        env.vars.remove(SSH_VAR);
        assert!(!env.vars.contains_key("SystemRoot"));
        let out = command(&env, sub);
        assert_warned(&env, sub, &out, "ssh could not be started");
    }
}

/// With no variable set, the ssh is Windows OpenSSH's, under the world's own `SystemRoot`. The
/// throwaway one here is a link to the stand-in, which Windows would not start under that name.
/// (no plant)
#[cfg(unix)]
#[test]
fn with_no_variable_the_ssh_is_the_one_under_the_worlds_system_root() {
    let mut env = with_a_ready_lease();
    let root = env.dir.path().join("windows");
    let folder = root.join("System32").join("OpenSSH");
    let ssh = SshStandIn::exiting(&folder, 0);
    std::os::unix::fs::symlink(ssh.path(), folder.join("ssh.exe")).unwrap();
    env.vars.remove(SSH_VAR);
    env.vars
        .insert("SystemRoot".to_owned(), root.into_os_string());
    assert_eq!(stderr_of(&command(&env, "touch")), "");
    assert_eq!(ssh.starts(), 1);
    assert_eq!(ssh.args(), ARGUMENTS);
}

/// The warning's reason for a host that had not answered at the bound.
const STILL_STARTING: &str = "the host is still starting. Touch it again in a minute";

/// An ssh that does not end by the bound is ended, and is one warning line that says to touch again,
/// whatever the host's platform. The command does not wait for the stand-in to end by itself, which
/// takes it 12 seconds or more.
/// (plants rh8-no-bound, rh6-no-warning and rh17-old-words)
#[test]
fn an_ssh_that_hangs_is_ended_at_the_bound() {
    for (sub, platform) in SUBS
        .into_iter()
        .flat_map(|s| ["linux/arm64", "windows/amd64"].map(|p| (s, p)))
    {
        let mut env = with_a_ready_lease_on(platform);
        env.reach_bound = std::time::Duration::from_secs(3);
        let ssh = SshStandIn::hanging(&env.ssh_folder());
        env.name_ssh(&ssh);
        let out = command(&env, sub);
        assert_eq!(ssh.starts(), 1, "{sub} {platform}");
        assert_warned(&env, sub, &out, STILL_STARTING);
        #[cfg(target_os = "linux")]
        {
            let pid = ssh.pid().expect("The stand-in recorded its process");
            assert!(
                !Path::new(&format!("/proc/{pid}")).exists(),
                "{sub} {platform}: the ssh was ended"
            );
        }
    }
}

/// At the bound the ssh's own children end with it. The stand-in's child writes `outlived.txt` when
/// it is left to end by itself, about 12 seconds after its start. Only Windows ends a tree.
/// (plant rh12-tree-left)
#[cfg(windows)]
#[test]
fn at_the_bound_the_sshs_whole_process_tree_is_ended() {
    let mut env = with_a_ready_lease();
    env.reach_bound = std::time::Duration::from_secs(6);
    let ssh = SshStandIn::hanging(&env.ssh_folder());
    env.name_ssh(&ssh);
    let out = command(&env, "touch");
    assert_eq!(stderr_of(&out), warning("touch", STILL_STARTING));
    assert!(
        ssh.has("child-started.txt"),
        "The stand-in's child had started by the bound"
    );
    assert!(
        !ssh.wait_for("outlived.txt", std::time::Duration::from_secs(20)),
        "The stand-in's child outlived the bound"
    );
}

// What is not reached: each world here keeps its tripwire, which fails the test when it is started.

/// A pending lease has no host yet, so its touch starts no ssh, on any of the platforms.
/// (plant rh9-pending-reached)
#[test]
fn a_touch_of_a_pending_lease_starts_no_ssh() {
    for platform in ["linux/arm64", "linux/amd64", "windows/amd64"] {
        let env = Env::new();
        env.put(vec![lease_on(platform, "pending")]);
        let out = command(&env, "touch");
        assert_eq!(doc(&out)["state"], "pending", "{platform}");
        assert_eq!(stderr_of(&out), "", "{platform}");
        assert_eq!(env.tripwire.starts(), 0, "{platform}");
    }
}

/// The platform is matched whole: a ready lease on any other string, one that begins like a
/// supported platform's included, starts no ssh. (no plant)
#[test]
fn a_lease_on_any_other_platform_starts_no_ssh() {
    for platform in ["linux/riscv64", "windows/arm64", "darwin/arm64"] {
        for sub in SUBS {
            let env = with_a_ready_lease_on(platform);
            let out = command(&env, sub);
            assert_eq!(doc(&out)["state"], "ready", "{platform} {sub}");
            assert_eq!(stderr_of(&out), "", "{platform} {sub}");
            assert_eq!(env.tripwire.starts(), 0, "{platform} {sub}");
        }
    }
}

/// A touch or a renew that is refused, or that fails, starts no ssh, and prints its one error
/// document alone. (no plant)
#[test]
fn a_refused_or_failed_command_starts_no_ssh() {
    for sub in SUBS {
        for (records, exit) in [
            (vec![expired(ID_A)], 4),
            (vec![record(ID_A, "released", Some("fake"))], 4),
            (vec![record(ID_B, "ready", Some("fake"))], 3),
        ] {
            let env = Env::new();
            env.put(records);
            let out = command(&env, sub);
            assert_eq!(out.exit_code, exit, "{sub}");
            err(&out);
            assert_eq!(env.tripwire.starts(), 0, "{sub}");
        }
    }
}
