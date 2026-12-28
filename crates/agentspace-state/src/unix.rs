//! The same interface as windows.rs for a system other than Windows, with std's nearest
//! equivalents. NOT THE CONTRACT'S: contract v0's caller runs on Windows (state.md, D8), and
//! nothing here excludes the prototype, which locks with a share mode. It exists so that the crate
//! builds, and so a later caller has a place to start.

use crate::sys::{OpenFailure, ReplaceFailure};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;

/// `EINVAL`, the code given to a rename that failed with no code of its own (a path holding a NUL,
/// which std refuses before it calls the system). It is 22 on every system std supports here.
const EINVAL: u32 = 22;

/// Opens `leases.lock` and takes an advisory lock on it, which is let go when the file is closed.
///
/// A flock belongs to the open file description, so a child that any thread forks while the file is
/// open keeps the lock held until the child execs or exits, and a caller that drops the lock and
/// takes it again in that window reads `Held` (#0402, #0414). The measurements are in
/// agentspace-hosts' sys.rs, at its `open_lock`, and the exposure is left as it is (D147 E6).
pub fn open_lock(path: &Path) -> Result<File, OpenFailure> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|_| OpenFailure::Other)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(OpenFailure::Held),
        Err(TryLockError::Error(_)) => Err(OpenFailure::Other),
    }
}

/// Opens a file for reading. There is no share mode here.
pub fn open_read(path: &Path) -> io::Result<File> {
    File::open(path)
}

/// Makes a new temporary file, failing if it exists.
pub fn create_temp_file(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

/// What a replace does before its first rename: nothing here, since nothing holds a file against a
/// rename.
pub const OPEN_FIRST: Option<fn(&Path)> = None;

/// Renames `from` over `to`, which is atomic on these systems; `temp` is not needed. It is one
/// attempt, since nothing here holds a file against a rename, so every failure is `Other` with
/// the system's code.
pub fn replace(_temp: &File, from: &Path, to: &Path) -> Result<(), ReplaceFailure> {
    fs::rename(from, to)
        .map_err(|e| ReplaceFailure::Other(e.raw_os_error().map_or(EINVAL, |c| c.cast_unsigned())))
}

/// A replace's error code as the text that names it: `error <n>`, the number alone, as the Windows
/// half gives `Windows error <n>`, so the text never carries a path or the system's own words
/// (state.md, Replacing a file).
pub fn describe_code(code: u32) -> String {
    format!("error {code}")
}
