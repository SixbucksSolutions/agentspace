//! An issue that could not write says which step failed and the system's own number (#0683; D252
//! A12), and names no path. In each test the system itself refuses, and the number is the one that a
//! direct call gets from the same refusal. Every file is in a throwaway home. Windows only.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
#![cfg(windows)]

mod common;
mod unwritten_support;

use std::fs;

use agentspace_credential::{CredFailure, issue};
use common::*;
use unwritten_support::*;

const USER: &str = "ubuntu";

fn refused(home: &Home) -> CredFailure {
    match issue(&home.home, ID, USER, 3600) {
        Ok(_) => panic!("The issue was refused"),
        Err(e) => e,
    }
}

#[test]
fn a_lease_folder_that_takes_no_new_file_names_the_private_keys_file_and_the_number() {
    let home = home_with_ca();
    let dir = home.lease_dir(ID);
    fs::create_dir_all(&dir).unwrap();
    let deny = Deny::on(&dir, "WD");
    let n = refusal_of_a_new_file(&dir);
    let failure = refused(&home);
    drop(deny);
    assert_eq!(
        failure.message,
        format!(
            "The lease's private key could not be kept from other users, so no certificate was issued: the private key's file could not be made: {n}. Nothing was recorded."
        )
    );
    assert_no_path(&failure.message);
    assert!(failure.leftovers.is_empty(), "Something was left");
    assert!(names(&dir).is_empty());
}

#[test]
fn a_lease_folder_that_cannot_be_made_names_the_number() {
    let home = home_with_ca();
    let leases = home.leases_dir();
    fs::create_dir_all(&leases).unwrap();
    let deny = Deny::on(&leases, "AD");
    let n = number_of(fs::create_dir(leases.join("probe")));
    let failure = refused(&home);
    drop(deny);
    assert_eq!(
        failure.message,
        format!(
            "The lease's credential could not be issued: the lease's folder could not be made: {n}. Nothing was recorded; try again."
        )
    );
    assert_no_path(&failure.message);
    assert!(names(&leases).is_empty());
}

#[test]
fn a_file_in_the_place_of_the_folder_for_leases_names_the_number() {
    let home = home_with_ca();
    let leases = home.leases_dir();
    fs::write(&leases, b"not a folder").unwrap();
    let n = number_of(fs::create_dir_all(&leases));
    let failure = refused(&home);
    assert_eq!(
        failure.message,
        format!(
            "The lease's credential could not be issued: the lease's folder could not be made: {n}. Nothing was recorded; try again."
        )
    );
    assert_no_path(&failure.message);
}
