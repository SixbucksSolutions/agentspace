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

use agentspace_state::{lock, read, write, write_atomically, write_atomically_within};
use common::*;
use disk_support::{sandbox, state_of};
use scan_support::hold_until_opened;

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
    let holder = hold_until_opened(&p);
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
    let holder = hold_until_opened(&p);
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
    let holder = hold_until_opened(&p);
    let result = write(t.path(), &state_of(vec![ready(ID_A, "demo")]), &g);
    assert_eq!(result, Ok(()));
    assert!(holder.join().unwrap(), "The writer's open ended the hold");
    assert_eq!(read(t.path()).unwrap().leases[0].id, ID_A);
    assert_eq!(names_in(t.path()), ["leases.json", "leases.lock"]);
}
