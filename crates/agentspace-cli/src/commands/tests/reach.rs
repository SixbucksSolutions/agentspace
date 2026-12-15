//! What a `touch` and a `renew` do to reach the lease's host, against stand-ins for ssh in
//! throwaway folders (lease-api.md, `agentspace lease touch` and `agentspace lease renew`;
//! docs/state.md, What a recorded touch adds; D171 G4, D172 K6 and K7; E1.08-T01-S02, #0469).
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
