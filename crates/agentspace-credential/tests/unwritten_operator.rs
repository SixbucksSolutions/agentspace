//! The operator's key or certificate for a host that could not be written says which step failed and
//! the system's own number (#0683; D252 A12), and names no path; a certificate already in place stays
//! byte for byte. In each test the system itself refuses, and the number is the one that a direct call
//! gets from the same refusal. Every file is in a throwaway home. Windows only.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
#![cfg(windows)]

mod common;
mod unwritten_support;

use std::fs;
use std::path::PathBuf;

use agentspace_credential::{CredFailure, ensure_operator_key, sign_operator_certificate};
use common::*;
use unwritten_support::*;

const PROJECT: &str = "demo";
const CERT: &str = "id_ed25519-cert.pub";

fn failure<T>(made: Result<T, CredFailure>) -> CredFailure {
    match made {
        Ok(_) => panic!("The call was refused"),
        Err(e) => e,
    }
}

/// A home whose host has its key and a certificate.
struct Signed {
    home: Home,
    dir: PathBuf,
    certificate: Vec<u8>,
}

fn signed() -> Signed {
    let home = home_with_ca();
    if let Err(e) = ensure_operator_key(&home.home, PROJECT) {
        panic!("Setup: the key was not made: {}", e.message);
    }
    if let Err(e) = sign_operator_certificate(&home.home, PROJECT, now()) {
        panic!("Setup: the certificate was not signed: {}", e.message);
    }
    let dir = home.host_dir(PROJECT);
    let certificate = fs::read(dir.join(CERT)).unwrap();
    Signed {
        home,
        dir,
        certificate,
    }
}

/// The signing fails at `step`, with nothing left and the certificate as it was.
fn assert_refused<T>(signed: &Signed, hold: T, step: &str, number: &str) {
    let failure = failure(sign_operator_certificate(
        &signed.home.home,
        PROJECT,
        now() + 60,
    ));
    drop(hold);
    assert_eq!(
        failure.message,
        format!(
            "The operator's certificate for the host could not be signed: {step}: {number}. The certificate already in place was not changed; try again."
        )
    );
    assert_no_path(&failure.message);
    assert!(failure.leftovers.is_empty(), "Something was left");
    assert_eq!(fs::read(signed.dir.join(CERT)).unwrap(), signed.certificate);
    assert_eq!(names(&signed.dir), ["id_ed25519", CERT, "id_ed25519.pub"]);
}

#[test]
fn a_certificate_that_cannot_be_moved_into_place_names_the_number() {
    let signed = signed();
    let held = hold_against_a_move(&signed.dir.join(CERT));
    let n = refusal_of_a_move_over(&signed.dir.join(CERT));
    assert_refused(
        &signed,
        held,
        "the certificate could not be moved into place",
        &n,
    );
}

#[test]
fn a_host_folder_that_takes_no_new_file_names_the_number_at_a_signing() {
    let signed = signed();
    let deny = Deny::on(&signed.dir, "WD");
    let n = refusal_of_a_new_file(&signed.dir);
    assert_refused(&signed, deny, "the public key could not be written", &n);
}

#[test]
fn a_host_folder_that_takes_no_new_file_names_the_private_keys_file_and_the_number() {
    let home = home_with_ca();
    let dir = home.host_dir(PROJECT);
    fs::create_dir_all(&dir).unwrap();
    let deny = Deny::on(&dir, "WD");
    let n = refusal_of_a_new_file(&dir);
    let failure = failure(ensure_operator_key(&home.home, PROJECT));
    drop(deny);
    assert_eq!(
        failure.message,
        format!(
            "The operator's private key could not be kept from other users, so it was not kept: the private key's file could not be made: {n}. Nothing was changed."
        )
    );
    assert_no_path(&failure.message);
    assert!(failure.leftovers.is_empty(), "Something was left");
    assert!(names(&dir).is_empty());
}

#[test]
fn a_host_folder_that_cannot_be_made_names_the_number() {
    let home = home_with_ca();
    let hosts = home.home.join(".agentspace").join("hosts");
    fs::create_dir_all(&hosts).unwrap();
    let deny = Deny::on(&hosts, "AD");
    let n = number_of(fs::create_dir(hosts.join("probe")));
    let failure = failure(ensure_operator_key(&home.home, PROJECT));
    drop(deny);
    assert_eq!(
        failure.message,
        format!(
            "The operator's key for the host could not be made: the host's folder could not be made: {n}. Nothing was changed; try again."
        )
    );
    assert_no_path(&failure.message);
}
