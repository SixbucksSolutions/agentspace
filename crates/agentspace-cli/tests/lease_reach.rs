//! What the ssh that `touch` and `renew` reach a lease's host with is given by the built program,
//! and the order of a renew's two warnings (lease-api.md, `agentspace lease touch`, `agentspace
//! lease renew` and Output; D171 G4, D172 K6; E1.08-T01-S02, #0469).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. Each test names the plant of
//! `conformance/lease-cli/plants/patches` it MUST fail on, as `(plant <tag>)`, or says that no plant
//! is named for it. The rest of the rule is checked in process, in src/commands/tests/reach.rs.
//!
//! **The stand-in records only whether a variable is defined, never its value**, and only for a
//! fixed list of names (tests/common/ssh_stand_in.rs).

mod common;
#[path = "common/fake_driver.rs"]
mod fake_driver;
#[path = "common/lab.rs"]
mod lab;

use common::ssh_stand_in::{CHATTER, SSH_VAR, SshStandIn};
use common::{Run, args, command, run_command};
use lab::{ID1, Lab, NOW, Rec};
use std::process::Stdio;

/// The start of 2099, in seconds since the Unix epoch: the built program reads the real clock.
const FAR_OFF: i64 = 4_070_908_800;

/// Runs the built program's `touch` of a ready lease with each of the variables below set, against a
/// stand-in that exits with `code`, and returns the run and the stand-in, whose folder the lab holds.
fn touch_with_every_variable_set(code: i32) -> (Lab, SshStandIn, Run) {
    let lab = Lab::new();
    lab.seed(&[Rec::ready(ID1, "swim").expiring(FAR_OFF)]);
    let ssh = SshStandIn::exiting(&lab.ssh_folder(), code);
    let mut cmd = command(&args(&["lease", "touch", ID1]));
    cmd.env(SSH_VAR, ssh.value())
        .env("AGENTSPACE_STATE_DIR", &lab.state)
        .env("AGENTSPACE_NESTED", "1")
        .env("AGENTSPACE_NO_PROOF", "1")
        .env("AGENTSPACE_NO_START", "1")
        .env("STAND_IN_POSIX_FD_STATE", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let run = run_command(cmd);
    assert_eq!(run.status, Some(0));
    assert_eq!(ssh.starts(), 1);
    (lab, ssh, run)
}

fn is_defined(ssh: &SshStandIn, name: &str) -> bool {
    ssh.defined().iter().any(|n| n == name)
}

/// The program's caller may be a nested one, and the ssh MUST NOT inherit that.
/// (plant rh4-nested-left)
#[test]
fn the_ssh_does_not_inherit_agentspace_nested() {
    let (_lab, ssh, _run) = touch_with_every_variable_set(0);
    assert!(!is_defined(&ssh, "AGENTSPACE_NESTED"));
}

/// The variable that tells a host that a connection is no proof MUST NOT reach the ssh whose one
/// purpose is proof. (plant rh5-no-proof-left)
#[test]
fn the_ssh_does_not_inherit_agentspace_no_proof() {
    let (_lab, ssh, _run) = touch_with_every_variable_set(0);
    assert!(!is_defined(&ssh, "AGENTSPACE_NO_PROOF"));
}

/// An inherited `AGENTSPACE_NO_START` is the caller's own choice, and is left; a `*_POSIX_FD_STATE`
/// is removed, as from every program agentspace starts (#0026). (no plant)
#[test]
fn the_ssh_keeps_no_start_and_gets_no_posix_fd_state() {
    let (_lab, ssh, _run) = touch_with_every_variable_set(0);
    assert_eq!(ssh.defined(), ["AGENTSPACE_NO_START"]);
}

/// Nothing the ssh writes is shown, whether it ends well or not. (no plant)
#[test]
fn nothing_the_ssh_writes_is_shown() {
    for code in [0, 255] {
        let (_lab, _ssh, run) = touch_with_every_variable_set(code);
        let stdout = String::from_utf8_lossy(&run.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&run.stderr).into_owned();
        for said in CHATTER {
            assert!(!stdout.contains(said) && !stderr.contains(said), "{code}");
        }
        let want = if code == 0 {
            String::new()
        } else {
            "agentspace lease touch: warning: The lease's host could not be reached: ssh exited \
             255. Its proof of life is recorded on this machine only.\n"
                .to_owned()
        };
        assert_eq!(stderr, want);
        assert_eq!(stdout.lines().count(), 1, "The document alone");
    }
}

/// A renew that could neither update the stable alias nor reach the host has both warnings, the
/// stable alias's first, and neither holds a path, the lease's alias or its ID.
/// (plants rh2-renew-no-ssh and rh6-no-warning)
#[test]
fn a_renew_with_both_warnings_gives_the_stable_aliass_first() {
    let mut lab = Lab::new();
    let h = lab.fake("ec2");
    h.write_alias_files();
    let ssh = SshStandIn::exiting(&lab.ssh_folder(), 255);
    lab.name_ssh(&ssh);
    let lease = Rec::ready(ID1, "swim")
        .driver(Some("ec2"))
        .expiring(NOW + 1800);
    lab.seed(std::slice::from_ref(&lease));
    lab.seed_alias(&lease);
    // A person's own file at the stable alias's place, which is never written over.
    std::fs::write(lab.stable_file("swim", "linux/arm64"), b"Host mine\n").unwrap();
    let ran = lab.run(&["lease", "renew", ID1]);
    assert_eq!(ran.code, 0);
    let stderr = String::from_utf8_lossy(&ran.stderr).into_owned();
    let lines: Vec<&str> = stderr.lines().collect();
    assert_eq!(lines.len(), 2, "Two lines, one for each");
    assert!(lines[0].starts_with(
        "agentspace lease renew: warning: The stable host alias agentspace-project.swim could not \
         be updated: "
    ));
    assert_eq!(
        lines[1],
        "agentspace lease renew: warning: The lease's host could not be reached: ssh exited 255. \
         Its proof of life is recorded on this machine only."
    );
    assert!(!stderr.contains(&lease.alias()) && !stderr.contains(ID1));
    assert!(!stderr.contains(&*lab.root.to_string_lossy()));
    assert_eq!(ssh.starts(), 1);
}
