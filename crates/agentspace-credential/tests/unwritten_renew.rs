//! A renewal that could not write says which step failed and the system's own number (#0683; D252
//! A12), leaves the previous certificate byte for byte, and names no path. In each test the system
//! itself refuses, and the number is the one that a direct call gets from the same refusal. Every file
//! is in a throwaway home. Windows only.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
#![cfg(windows)]

mod common;
mod unwritten_support;

use std::fs;
use std::path::PathBuf;

use agentspace_credential::{CredFailure, RenewGuard, issue, renew};
use common::*;
use unwritten_support::*;

const USER: &str = "ubuntu";
const TTL: u32 = 3600;
const CERT: &str = "id_ed25519-cert.pub";

struct Issued {
    home: Home,
    dir: PathBuf,
    certificate: Vec<u8>,
}

fn issued() -> Issued {
    let home = home_with_ca();
    if let Err(e) = issue(&home.home, ID, USER, TTL) {
        panic!("Setup: the issue failed: {}", e.message);
    }
    let dir = home.lease_dir(ID);
    let certificate = fs::read(dir.join(CERT)).unwrap();
    Issued {
        home,
        dir,
        certificate,
    }
}

fn refused(renewed: Result<RenewGuard, CredFailure>) -> CredFailure {
    match renewed {
        Ok(_) => panic!("The renewal was refused"),
        Err(e) => e,
    }
}

/// The renewal fails at `step`, with nothing left and the previous certificate as it was. `hold` is
/// what refuses it, and is dropped before the certificate is read.
fn assert_refused<T>(issued: &Issued, hold: T, step: &str, number: &str) {
    let failure = refused(renew(&issued.home.home, ID, USER, TTL * 2));
    drop(hold);
    assert_eq!(
        failure.message,
        format!(
            "The lease's certificate could not be renewed: {step}: {number}. Nothing was changed; try again."
        )
    );
    assert_no_path(&failure.message);
    assert!(failure.leftovers.is_empty(), "Something was left");
    assert_eq!(fs::read(issued.dir.join(CERT)).unwrap(), issued.certificate);
    assert_eq!(names(&issued.dir), ["id_ed25519", CERT, "id_ed25519.pub"]);
}

#[test]
fn a_certificate_that_cannot_be_moved_into_place_names_the_number() {
    let issued = issued();
    let held = hold_against_a_move(&issued.dir.join(CERT));
    let n = refusal_of_a_move_over(&issued.dir.join(CERT));
    assert_refused(
        &issued,
        held,
        "the certificate could not be moved into place",
        &n,
    );
}

#[test]
fn a_certificate_that_cannot_be_copied_names_the_number() {
    let issued = issued();
    let held = hold_alone(&issued.dir.join(CERT));
    let probe = issued.dir.join("probe");
    let n = number_of(fs::copy(issued.dir.join(CERT), &probe));
    assert!(!probe.exists());
    assert_refused(
        &issued,
        held,
        "the previous certificate could not be kept",
        &n,
    );
}

#[test]
fn a_public_key_that_cannot_be_read_names_the_number() {
    let issued = issued();
    let public = issued.dir.join("id_ed25519.pub");
    let held = hold_alone(&public);
    let n = number_of(fs::read(&public));
    assert_refused(&issued, held, "the public key could not be read", &n);
}

#[test]
fn a_lease_folder_that_takes_no_new_file_names_the_number() {
    let issued = issued();
    let deny = Deny::on(&issued.dir, "WD");
    let n = refusal_of_a_new_file(&issued.dir);
    assert_refused(&issued, deny, "the public key could not be written", &n);
}

#[test]
fn a_previous_certificate_that_cannot_be_put_back_names_the_number() {
    let issued = issued();
    let guard = match renew(&issued.home.home, ID, USER, TTL * 2) {
        Ok(guard) => guard,
        Err(e) => panic!("Setup: the renewal failed: {}", e.message),
    };
    let held = hold_against_a_move(&issued.dir.join(CERT));
    let n = refusal_of_a_move_over(&issued.dir.join(CERT));
    let failure = guard.rollback().expect_err("The rollback was refused");
    drop(held);
    assert_eq!(
        failure.message,
        format!(
            "The lease's previous certificate could not be put back: the previous certificate could not be moved back: {n}. Some files of the failed renewal were left."
        )
    );
    assert_no_path(&failure.message);
    let kept = names(&issued.dir)
        .into_iter()
        .find(|name| name.ends_with("-previous-cert.pub"))
        .expect("The previous certificate is kept");
    assert_eq!(fs::read(issued.dir.join(kept)).unwrap(), issued.certificate);
}
