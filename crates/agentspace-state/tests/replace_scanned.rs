//! A replace of a file that a virus scanner still holds (#0636; docs/state.md, Replacing a file):
//! the writer opens the file for reading before it renames over it, which is what ends the hold
//! that `scan_support` makes, as it kept Windows Defender's from being met.
//!
//! Without that open each write here is refused with Windows error 5 until its wait has passed.
//!
//! Windows only. Only throwaway folders under the temp folder are touched.
#![cfg(windows)]

mod common;
mod disk_support;
mod scan_support;

use std::fs;
use std::path::Path;
use std::time::Duration;

use agentspace_state::{
    WriteFailure, lock, read, write, write_atomically, write_atomically_within,
};
use common::*;
use disk_support::{sandbox, state_of};
use scan_support::hold_until_opened;

/// How long the hold stays once the file is opened, where the writer waits for it.
const SOON: Duration = Duration::from_millis(100);

fn names_in(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn the_keepers_writer_replaces_a_file_that_is_held_until_it_is_opened() {
    let t = sandbox();
    let p = t.path().join("board-holder.json");
    let holder = hold_until_opened(&p, SOON);
    let result = write_atomically(&p, b"new").map_err(|e| e.to_string());
    assert_eq!(result, Ok(()));
    assert!(holder.join().unwrap(), "The writer's open ended the hold");
    assert_eq!(fs::read(&p).unwrap(), b"new");
    assert_eq!(names_in(t.path()), ["board-holder.json"]);
}

#[test]
fn a_writer_with_a_wait_of_its_own_does_the_same() {
    let t = sandbox();
    let p = t.path().join("hosts.json");
    let holder = hold_until_opened(&p, SOON);
    let result = write_atomically_within(&p, b"new", Duration::from_secs(10));
    assert_eq!(result, Ok(()));
    assert!(holder.join().unwrap(), "The writer's open ended the hold");
    assert_eq!(fs::read(&p).unwrap(), b"new");
    assert_eq!(names_in(t.path()), ["hosts.json"]);
}

#[test]
fn the_lease_state_files_writer_does_the_same() {
    let t = sandbox();
    let p = t.path().join("leases.json");
    let g = lock(t.path()).unwrap();
    let holder = hold_until_opened(&p, SOON);
    let result = write(t.path(), &state_of(vec![ready(ID_A, "demo")]), &g);
    assert_eq!(result, Ok(()));
    assert!(holder.join().unwrap(), "The writer's open ended the hold");
    assert_eq!(read(t.path()).unwrap().leases[0].id, ID_A);
    assert_eq!(names_in(t.path()), ["leases.json", "leases.lock"]);
}

/// An open that Windows itself keeps waiting is left when the wait ends: the write fails as in use,
/// with no temporary file, long before the open comes back. The next write is not harmed by it.
#[test]
fn a_write_whose_open_does_not_come_back_ends_with_its_wait() {
    let t = sandbox();
    let p = t.path().join("hosts.json");
    let holder = hold_until_opened(&p, Duration::from_secs(8));
    // A write that waited for the open would find the hold gone, and go through.
    let result = write_atomically_within(&p, b"new", Duration::from_millis(500));
    assert_eq!(result, Err(WriteFailure::StayedInUse(5)));
    assert_eq!(names_in(t.path()), ["hosts.json"]);
    assert!(holder.join().unwrap(), "The writer's open was made");
    let next = write_atomically_within(&p, b"next", Duration::from_secs(10));
    assert_eq!(next, Ok(()));
    assert_eq!(fs::read(&p).unwrap(), b"next");
    assert_eq!(names_in(t.path()), ["hosts.json"]);
}
