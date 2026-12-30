//! Opening the lock files, reading, and writing in place, the way docs/state.md says (The host
//! registry lock, The provisioning run's lock, Replacing a file, Agentspace's host keys). Everything here is safe std: on Windows the share
//! mode is `OpenOptionsExt::share_mode`, and elsewhere an advisory lock, which is not the contract's
//! (docs/state.md, D8). std opens every handle non-inheritable: on Windows a program a process
//! starts never holds a lock, and on Unix (close-on-exec) it holds none once it has exec'd, though
//! between its fork and its exec a child holds a duplicate of each open descriptor (see `open_lock`
//! in the non-Windows module).

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;

/// Why a lock file could not be opened.
#[derive(Debug, PartialEq, Eq)]
pub enum OpenFailure {
    /// Another process holds it: the only failure that is tried again.
    Held,
    /// The file is missing, and the caller asked for no creation.
    Missing,
    /// Anything else, such as access denied or a folder at its path.
    Other,
}

#[cfg(windows)]
mod imp {
    use super::{File, OpenFailure, OpenOptions, Path, io};
    use std::os::windows::fs::OpenOptionsExt;

    /// ERROR_SHARING_VIOLATION and ERROR_LOCK_VIOLATION: another process holds the file.
    const SHARING_VIOLATION: i32 = 32;
    const LOCK_VIOLATION: i32 = 33;
    /// ERROR_ACCESS_DENIED: also what a file gives that another program is just removing.
    const ACCESS_DENIED: i32 = 5;
    /// FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE.
    const SHARE_ALL: u32 = 1 | 2 | 4;
    /// FILE_SHARE_READ | FILE_SHARE_WRITE: no program removes, renames or replaces the file.
    const SHARE_NO_DELETE: u32 = 1 | 2;

    /// Opens a lock file for reading and writing with share mode 0.
    pub fn open_lock(path: &Path, create: bool) -> Result<File, OpenFailure> {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create(create)
            .truncate(false)
            .share_mode(0)
            .open(path)
            .map_err(|e| match e.raw_os_error() {
                Some(SHARING_VIOLATION | LOCK_VIOLATION) => OpenFailure::Held,
                _ if e.kind() == io::ErrorKind::NotFound => OpenFailure::Missing,
                _ => OpenFailure::Other,
            })
    }

    /// Opens a file for reading sharing read, write and delete, so that a reader never blocks a
    /// writer's rename.
    pub fn open_read(path: &Path) -> io::Result<File> {
        OpenOptions::new()
            .read(true)
            .share_mode(SHARE_ALL)
            .open(path)
    }

    /// Opens a file that is there for reading and writing in place, sharing read and write and not
    /// delete, so that other programs read it and append to it, and none renames over it.
    pub fn open_in_place(path: &Path) -> io::Result<File> {
        OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(SHARE_NO_DELETE)
            .open(path)
    }

    /// Whether an open failed only because another program has the file open for the moment.
    pub fn is_held(e: &io::Error) -> bool {
        matches!(e.raw_os_error(), Some(SHARING_VIOLATION | LOCK_VIOLATION))
    }

    /// Whether a removal failed for a cause that passes: another program has the file open, or is
    /// removing it at the same time.
    pub fn may_be_going(e: &io::Error) -> bool {
        is_held(e) || e.raw_os_error() == Some(ACCESS_DENIED)
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{File, OpenFailure, OpenOptions, Path, io};
    use std::fs::TryLockError;

    /// Opens a lock file for reading and writing and takes an advisory lock on it, let go when the
    /// file is closed.
    ///
    /// A flock belongs to the open file description, so a child that any thread forks while the
    /// file is open keeps the lock held, through its duplicate of the descriptor, until the child
    /// execs or exits. A caller that drops the lock and takes it again in that window reads `Held`.
    /// #0402 found it: at 6a08f21, where every agentspace-sync test World started a `cp` child,
    /// #0394's loaded loop 211 failed 5 of 20 iterations, and at its base, under the same load, 212
    /// failed 0 of 20. At bae1a6d, #0414's runs 576 and 578 passed 20 of 20 each beside a two-slot
    /// load, with the host's CPU busy medians at 83% and 100% over each loop. The remaining
    /// exposure is left as it is (D147 E6). The lease lock in agentspace-state has the same one.
    pub fn open_lock(path: &Path, create: bool) -> Result<File, OpenFailure> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(create)
            .truncate(false)
            .open(path)
            .map_err(|e| {
                if e.kind() == io::ErrorKind::NotFound {
                    OpenFailure::Missing
                } else {
                    OpenFailure::Other
                }
            })?;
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

    /// Opens a file that is there for reading and writing in place. With no share mode here,
    /// nothing stops a rename over it.
    pub fn open_in_place(path: &Path) -> io::Result<File> {
        OpenOptions::new().read(true).write(true).open(path)
    }

    /// No open here fails because another program has the file open.
    pub fn is_held(_: &io::Error) -> bool {
        false
    }

    /// No removal here fails for a cause that passes.
    pub fn may_be_going(_: &io::Error) -> bool {
        false
    }
}

pub use imp::{is_held, may_be_going, open_in_place, open_lock, open_read};
