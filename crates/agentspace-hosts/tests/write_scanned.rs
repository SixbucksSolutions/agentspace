//! The host registry's write over a `hosts.json` that a virus scanner still holds (#0636;
//! docs/state.md, Replacing a file). The hold is agentspace-state's own test support.
//!
//! Windows only. Only throwaway folders under the temp folder are touched.
#![cfg(windows)]

#[path = "../../agentspace-state/tests/scan_support/mod.rs"]
mod scan_support;

use std::time::Duration;

use agentspace_hosts::{Hosts, hosts_path, lock, read, write};

#[test]
fn the_registry_is_written_over_a_file_that_is_held_until_it_is_opened() {
    let home = tempfile::tempdir().unwrap();
    let held = lock(home.path()).unwrap();
    let soon = Duration::from_millis(100);
    let holder = scan_support::hold_until_opened(&hosts_path(home.path()), soon);
    let result = write(home.path(), &Hosts::default(), &held).map_err(|e| e.to_string());
    assert_eq!(result, Ok(()));
    assert!(holder.join().unwrap(), "The writer's open ended the hold");
    assert!(read(home.path()).unwrap().hosts.is_empty());
}
