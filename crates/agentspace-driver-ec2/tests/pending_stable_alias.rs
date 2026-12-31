//! `place_pending` and a project's stable alias (E1.0-T00-S02, #0284; docs/driver.md,
//! place_pending, step 2.6; docs/state.md, "A project's stable alias", Its writers, 2; D118; pin
//! S-RUNLOG, ruled as proposed in P11 for v1.0-T00b).
//!
//! RFC 2119 keywords in these comments, and the capitals are load-bearing. Every folder is a
//! throwaway one under the temp folder, with the context's ssh and state folders in it (P10). Each
//! test asserts one outcome and names the plant of the story's brief it is meant to fail on, or
//! says it guards a rule no plant breaks.
#![cfg(windows)]

mod common;
#[path = "common/pending.rs"]
mod pending;

use agentspace_driver_ec2::place_pending;
use common::*;
use pending::*;
use std::fs;

const PROJECT: &str = "agentspace";
const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";

/// A home with a CA, the proxy program beside the program, a state folder that is not the default,
/// and a ready host for `PROJECT`.
fn world() -> Fx {
    let mut fx = Fx::with_ca();
    fx.state_elsewhere();
    fx.write_hosts(&[H::ready(PROJECT)]);
    fx
}

/// `<ssh folder>\agentspace.d\agentspace-project.agentspace`, the `linux/arm64` stable alias.
fn stable_file(fx: &Fx) -> std::path::PathBuf {
    fx.ctx
        .ssh_dir
        .join("agentspace.d")
        .join(format!("agentspace-project.{PROJECT}"))
}

/// The stable alias docs/state.md gives for a lease's alias file: the owner mark, the host's
/// connection and file names, and every byte after the lease file's second line, worked out here from the spec.
fn copy_of(lease: &[u8]) -> Vec<u8> {
    let text = std::str::from_utf8(lease).unwrap();
    let tail = text.splitn(3, '\n').nth(2).unwrap();
    format!(
        "# agentspace project alias {PROJECT} linux/arm64; written by agentspace; it follows the \
         project's ready lease that expires last, and MUST NOT be edited\nHost \
         {PROJECT}-architect.{PROJECT}.project.agentspace agentspace-project.{PROJECT}\n{tail}"
    )
    .into_bytes()
}

/// Plant pl02-place: once `place_pending` has written a lease `ready`, it writes the project's
/// stable alias for the platform, a copy of that lease's alias file.
#[test]
fn place_pending_writes_the_projects_stable_alias() {
    let fx = world();
    fx.write_leases(&[L::pending(A, PROJECT)]);
    place_pending(&fx.ctx, PROJECT).expect("The call succeeds");
    let lease = fs::read(fx.alias_file_of(PROJECT, A)).unwrap();
    assert_eq!(fs::read(stable_file(&fx)).ok(), Some(copy_of(&lease)));
}

/// D259 H6. For a listed project the number goes between the preferred name and the file name.
#[test]
fn place_pending_of_a_listed_project_keeps_both_old_names() {
    let fx = world();
    fx.write_projects(&[PROJECT]);
    fx.write_leases(&[L::pending(A, PROJECT)]);
    place_pending(&fx.ctx, PROJECT).expect("The call succeeds");
    let lease = fs::read(fx.alias_file_of(PROJECT, A)).unwrap();
    let old = String::from_utf8(copy_of(&lease)).unwrap();
    let want = old.replacen(
        " agentspace-project.agentspace\n",
        " host-001.agentspace.project.agentspace agentspace-project.agentspace\n",
        1,
    );
    assert_ne!(want, old);
    assert_eq!(fs::read_to_string(stable_file(&fx)).ok(), Some(want));
}

/// Pin S-RUNLOG, which no plant of the 15 breaks: a stable alias that cannot be written leaves the
/// lease placed, and the call names the failure in its result.
#[test]
fn a_failed_stable_write_leaves_the_lease_placed_and_is_named_in_the_result() {
    let fx = world();
    fx.write_leases(&[L::pending(A, PROJECT)]);
    fs::create_dir_all(stable_file(&fx)).unwrap();
    let got = place_pending(&fx.ctx, PROJECT).expect("The call succeeds");
    assert_eq!(
        (got.placed, got.stable_alias.as_deref()),
        (
            1,
            Some("something at its place is not a file, so a person has to move it")
        )
    );
}

/// Pin S-RUNLOG, which no plant of the 15 breaks: a call whose stable alias write succeeded names
/// no failure.
#[test]
fn a_stable_write_that_succeeds_names_no_failure() {
    let fx = world();
    fx.write_leases(&[L::pending(A, PROJECT)]);
    let got = place_pending(&fx.ctx, PROJECT).expect("The call succeeds");
    assert_eq!(got.stable_alias, None);
}
