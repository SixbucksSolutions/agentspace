//! Whether a state file is there, and its opening for reading, while another program replaces it
//! (docs/state.md, Replacing a file; #0691).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! **On Windows a file that is being replaced is not there for a moment.** The rename that puts the new file
//! in its place takes the old name away first, and an open or a look in between gets "file not found", for as
//! long as the system interrupts the writer there: up to 113 milliseconds were seen, on a loaded host. **So a
//! reader MUST NOT take that answer for a file that does not exist**, which many read as no leases or no
//! hosts, before it has looked for the writer:
//! - **The writer's temporary file is beside it all that time**, `<file name>.<32 hex digits>.tmp`, so where
//!   one is there, the reader looks again, every 5 milliseconds for up to 2 seconds.
//! - **After that the file could not be read, and is never missing**: a failure of the kind
//!   [`ErrorKind::TimedOut`], which every reader already leaves alone.
//! - **With none there, the file is missing**, and that is answered at once, after one more look and list, since
//!   the rename can have ended between the first two.
//! - **A temporary file that nobody has written to for a minute counts for nothing**: a writer that was killed
//!   in the first write of a file leaves one for good.

use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read as _};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use crate::sys;

/// The times of [`settled`]'s rule.
#[derive(Clone, Copy)]
struct Timing {
    /// How long a file that is being replaced is looked for.
    wait: Duration,
    /// The gap between two looks.
    every: Duration,
    /// The age from which a temporary file is one that a killed writer left.
    stale: Duration,
}

const TIMING: Timing = Timing {
    wait: Duration::from_secs(2),
    every: Duration::from_millis(5),
    stale: Duration::from_secs(60),
};

/// Opens a state file for reading, sharing read, write and delete, so that a reader never blocks a writer's
/// rename. The kind [`ErrorKind::NotFound`] says that the file does not exist, and never that it is being
/// replaced.
pub fn open_state(path: &Path) -> io::Result<File> {
    settled(path, || sys::open_read(path))
}

/// The whole bytes of a state file, opened as [`open_state`] does, with its failures.
pub fn read_state(path: &Path) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let _ = open_state(path)?.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Whether anything is at a state file's path, a link followed. An error is one that was not told in time or
/// could not be looked at, and MUST NOT be taken for a file that is missing.
pub fn is_there(path: &Path) -> io::Result<bool> {
    match settled(path, || fs::metadata(path)) {
        Ok(_) => Ok(true),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(false),
        Err(e) => Err(e),
    }
}

/// What `look` answers for the file at `path`, once the file is not being replaced (this file's head).
pub(crate) fn settled<T>(path: &Path, look: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    settled_within(path, look, TIMING)
}

fn settled_within<T>(
    path: &Path,
    mut look: impl FnMut() -> io::Result<T>,
    timing: Timing,
) -> io::Result<T> {
    let from = Instant::now();
    let mut seen_missing = false;
    loop {
        let missing = match look() {
            Err(e) if e.kind() == ErrorKind::NotFound => e,
            other => return other,
        };
        if is_being_replaced(path, timing.stale) {
            if from.elapsed() >= timing.wait {
                return Err(io::Error::new(
                    ErrorKind::TimedOut,
                    "the file is being replaced",
                ));
            }
            seen_missing = false;
            std::thread::sleep(timing.every);
        } else if seen_missing {
            return Err(missing);
        } else {
            seen_missing = true;
        }
    }
}

/// Whether a writer's temporary file for `path` is in its folder, written to within `stale`. One whose time
/// cannot be read, or lies ahead, counts as new, and so does a folder that is there and cannot be listed whole:
/// nobody can tell then that no writer is at work.
fn is_being_replaced(path: &Path, stale: Duration) -> bool {
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return false;
    };
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) => return !matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory),
    };
    entries.into_iter().any(|entry| {
        let Ok(entry) = entry else {
            return true;
        };
        is_temporary_of(&entry.file_name(), name)
            && !entry.metadata().and_then(|m| m.modified()).is_ok_and(|at| {
                SystemTime::now()
                    .duration_since(at)
                    .is_ok_and(|a| a >= stale)
            })
    })
}

/// Whether `entry` is `<name>.<32 hex digits>.tmp`, the name that every replace of this crate gives its
/// temporary file.
fn is_temporary_of(entry: &OsStr, name: &OsStr) -> bool {
    let (Some(entry), Some(name)) = (entry.to_str(), name.to_str()) else {
        return false;
    };
    entry
        .strip_prefix(name)
        .and_then(|rest| rest.strip_prefix('.'))
        .and_then(|rest| rest.strip_suffix(".tmp"))
        .is_some_and(|hex| hex.len() == 32 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};

    const QUICK: Timing = Timing {
        wait: Duration::from_millis(200),
        every: Duration::from_millis(1),
        stale: Duration::from_secs(60),
    };
    const HEX: &str = "0123456789abcdef0123456789abcdef";

    fn folder() -> (tempfile::TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("leases.json");
        (folder, path)
    }

    fn temporary(path: &Path) -> PathBuf {
        path.with_file_name(format!("leases.json.{HEX}.tmp"))
    }

    fn not_there() -> io::Error {
        io::Error::from(ErrorKind::NotFound)
    }

    #[test]
    fn a_file_that_is_not_there_is_missing_at_once_after_two_looks() {
        let (_folder, path) = folder();
        let looks = Cell::new(0);
        let look = || -> io::Result<()> {
            looks.set(looks.get() + 1);
            Err(not_there())
        };
        let from = Instant::now();
        let e = settled(&path, look).unwrap_err();
        assert_eq!((e.kind(), looks.get()), (ErrorKind::NotFound, 2));
        assert!(from.elapsed() < Duration::from_secs(1), "It does not wait");
        assert_eq!(open_state(&path).unwrap_err().kind(), ErrorKind::NotFound);
        assert!(!is_there(&path).unwrap());
        let below = path.join("no folder").join("x.json");
        assert!(!is_there(&below).unwrap(), "A folder that is not there");
    }

    #[test]
    fn a_file_that_is_being_replaced_is_looked_for_until_it_is_there_again() {
        let (_folder, path) = folder();
        fs::write(temporary(&path), b"new").unwrap();
        let looks = Cell::new(0);
        let look = || {
            looks.set(looks.get() + 1);
            if looks.get() < 20 {
                Err(not_there())
            } else {
                Ok(looks.get())
            }
        };
        assert_eq!(settled(&path, look).unwrap(), 20);
    }

    /// The rename ended between the look and the list, so no temporary file is there and the file is.
    #[test]
    fn a_replace_that_ends_between_a_look_and_the_list_is_not_a_missing_file() {
        let (_folder, path) = folder();
        let first = Cell::new(true);
        let look = || {
            if first.replace(false) {
                Err(not_there())
            } else {
                Ok("there")
            }
        };
        assert_eq!(settled(&path, look).unwrap(), "there");
    }

    #[test]
    fn a_file_that_does_not_come_back_could_not_be_read_and_is_not_missing() {
        let (_folder, path) = folder();
        fs::write(temporary(&path), b"new").unwrap();
        let from = Instant::now();
        let e = settled_within(&path, || File::open(&path), QUICK).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::TimedOut);
        assert!(from.elapsed() >= QUICK.wait);
        assert!(
            is_there(&path).is_err(),
            "And nobody is told that it is missing"
        );
        assert_eq!(read_state(&path).unwrap_err().kind(), ErrorKind::TimedOut);
    }

    #[test]
    fn a_temporary_file_a_minute_old_or_of_another_name_counts_for_nothing() {
        let (_folder, path) = folder();
        let old = File::create(temporary(&path)).unwrap();
        let at = SystemTime::now() - Duration::from_secs(61);
        old.set_modified(at).unwrap();
        drop(old);
        for other in [
            format!("hosts.json.{HEX}.tmp"),
            format!("leases.json.{HEX}"),
            format!("leases.json.{HEX}.tmp.x"),
            format!("leases.json.{}.tmp", &HEX[1..]),
            format!("leases.json.{}g.tmp", &HEX[1..]),
            "leases.json.tmp".to_string(),
        ] {
            fs::write(path.with_file_name(other), b"x").unwrap();
        }
        let from = Instant::now();
        assert_eq!(open_state(&path).unwrap_err().kind(), ErrorKind::NotFound);
        assert!(from.elapsed() < Duration::from_secs(1), "It does not wait");
    }

    /// A folder whose files can be opened by name and that cannot be listed.
    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_listed_is_not_taken_for_one_with_no_writer() {
        use std::os::unix::fs::PermissionsExt as _;
        let (folder, path) = folder();
        let access = |mode| {
            fs::set_permissions(folder.path(), fs::Permissions::from_mode(mode)).unwrap();
        };
        access(0o300);
        // A user who may list every folder, as root may, has nothing to see here.
        let listed = fs::read_dir(folder.path()).is_ok();
        let e = settled_within(&path, || File::open(&path), QUICK).unwrap_err();
        access(0o700);
        assert!(listed || e.kind() == ErrorKind::TimedOut, "{:?}", e.kind());
    }

    #[test]
    fn another_failure_is_given_at_once() {
        let (_folder, path) = folder();
        fs::write(temporary(&path), b"new").unwrap();
        let looks = Cell::new(0);
        let look = || -> io::Result<()> {
            looks.set(looks.get() + 1);
            Err(io::Error::from(ErrorKind::PermissionDenied))
        };
        assert_eq!(
            settled(&path, look).unwrap_err().kind(),
            ErrorKind::PermissionDenied
        );
        assert_eq!(looks.get(), 1);
    }

    /// The real thing, with more readers than the machine has processors, so that the writer is interrupted. It
    /// seldom is in 3 seconds: without the wait this passed on Windows in 24 of 24 runs, so it is no proof by
    /// itself. The tests above are, and docs/state.md has what a longer look at both ways gave.
    #[test]
    fn no_reader_finds_a_file_missing_while_it_is_replaced_again_and_again() {
        let (_folder, path) = folder();
        crate::write_atomically(&path, b"old").unwrap();
        let done = AtomicBool::new(false);
        let processors = std::thread::available_parallelism().map_or(4, usize::from);
        let readers = 48.max(3 * processors);
        std::thread::scope(|s| {
            let readers: Vec<_> = (0..readers)
                .map(|n| {
                    let (path, done) = (&path, &done);
                    s.spawn(move || {
                        let mut wrong = 0;
                        while !done.load(Ordering::SeqCst) {
                            let sound = if n % 4 == 0 {
                                is_there(path).is_ok_and(|there| there)
                            } else {
                                read_state(path).is_ok_and(|b| b == b"old" || b == b"newer")
                            };
                            wrong += u32::from(!sound);
                        }
                        wrong
                    })
                })
                .collect();
            let from = Instant::now();
            let mut refused = 0;
            while from.elapsed() < Duration::from_secs(3) {
                for bytes in [&b"newer"[..], b"old"] {
                    refused += u32::from(crate::write_atomically(&path, bytes).is_err());
                }
            }
            done.store(true, Ordering::SeqCst);
            let wrong: u32 = readers.into_iter().map(|r| r.join().unwrap()).sum();
            assert_eq!((wrong, refused), (0, 0));
        });
    }
}
