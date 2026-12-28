//! Puts a stand-in program that was just built in its place, and links to it, on a host where
//! another program may still hold it (#0638).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! Several test programs can build one stand-in at the same time. Until #0638 each renamed its own
//! over the one in place, and a link to the one being replaced failed: not found on Linux, 2 of 100
//! programs, and most likely error 5 on Windows, 3 of 40 under load (2026-12-28). So nothing is
//! replaced. A refused link is tried again as well, for LIMIT at most, since another program, such as a
//! scanner, MAY hold a file that was made a moment ago.

use std::fs;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(10);

/// Links `to` to the program `from`. `Ok(false)` when there is something at `to` already, which is
/// never replaced.
///
/// The program is opened for reading first, so that one that cannot be read yet is tried again too.
pub fn link(from: &Path, to: &Path) -> io::Result<bool> {
    let until = Instant::now() + LIMIT;
    loop {
        match fs::File::open(from).and_then(|_| fs::hard_link(from, to)) {
            Ok(()) => return Ok(true),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
            Err(e) if Instant::now() >= until => return Err(e),
            Err(_) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

/// Puts the program built at `own` in place as `program`, and removes `own`. When another test
/// program has put its own there first, that one stays: replacing it would take it from under a
/// test that is linking to it.
pub fn put_in_place(own: &Path, program: &Path) {
    let placed = link(own, program);
    let _ = fs::remove_file(own);
    if let Err(e) = placed {
        panic!("The stand-in was not put in place: {e}");
    }
}
