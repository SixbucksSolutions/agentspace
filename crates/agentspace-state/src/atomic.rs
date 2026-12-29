//! `write_atomically`: the keeper's and the operator's JSON files, replaced the way state.md,
//! Replacing a file, says, over the same temporary-file and replace layer as the lease state file.

use crate::sys::{self, ReplaceFailure};
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long a rename that finds the file held is tried again for the keeper's JSON files
/// (state.md, Replacing a file).
const REPLACE_WAIT: Duration = Duration::from_secs(5);
/// The gap between tries (state.md, The keeper's files: every 50 milliseconds).
const RETRY_EVERY: Duration = Duration::from_millis(50);

/// Why a file was not replaced: the step that failed, and the system's own error number where the
/// system gave one (state.md, Replacing a file). Its text is agentspace's words and that number
/// alone (`sys::describe_code`): never the system's words, a path or a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteFailure {
    /// The path names no file.
    NoFileName,
    /// The temporary file could not be made.
    CannotMakeTemporary(Option<u32>),
    /// The new content could not be written to the temporary file.
    CannotWriteTemporary(Option<u32>),
    /// The temporary file could not be flushed to the disk.
    CannotFlushTemporary(Option<u32>),
    /// A folder is where the file belongs.
    FolderInItsPlace,
    /// The temporary file could not be moved over the file, for a reason that waiting does not
    /// change. It is never tried again.
    CannotReplace(u32),
    /// The file was in use until the wait ran out. The number is the last try's.
    StayedInUse(u32),
}

impl WriteFailure {
    /// The system's error number, where the system gave one.
    pub fn code(self) -> Option<u32> {
        match self {
            WriteFailure::NoFileName | WriteFailure::FolderInItsPlace => None,
            WriteFailure::CannotMakeTemporary(code)
            | WriteFailure::CannotWriteTemporary(code)
            | WriteFailure::CannotFlushTemporary(code) => code,
            WriteFailure::CannotReplace(code) | WriteFailure::StayedInUse(code) => Some(code),
        }
    }

    /// `words`, and then the system's error number where there is one: `<words>: Windows error
    /// <n>` on Windows and `<words>: error <n>` elsewhere. A writer with words of its own (the lease
    /// state file's) names the number through this.
    pub(crate) fn with_code(self, words: &str) -> String {
        match self.code() {
            Some(code) => format!("{words}: {}", sys::describe_code(code)),
            None => words.to_string(),
        }
    }

    /// The kind an `io::Error` of this failure has.
    fn kind(self) -> io::ErrorKind {
        match self {
            WriteFailure::NoFileName => io::ErrorKind::InvalidInput,
            WriteFailure::StayedInUse(_) => io::ErrorKind::TimedOut,
            WriteFailure::FolderInItsPlace | WriteFailure::CannotReplace(_) => io::ErrorKind::Other,
            WriteFailure::CannotMakeTemporary(code)
            | WriteFailure::CannotWriteTemporary(code)
            | WriteFailure::CannotFlushTemporary(code) => code.map_or(io::ErrorKind::Other, |c| {
                io::Error::from_raw_os_error(c.cast_signed()).kind()
            }),
        }
    }
}

impl fmt::Display for WriteFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.with_code(match self {
            WriteFailure::NoFileName => "the path names no file",
            WriteFailure::CannotMakeTemporary(_) => "the temporary file could not be made",
            WriteFailure::CannotWriteTemporary(_) => "the temporary file could not be written",
            WriteFailure::CannotFlushTemporary(_) => {
                "the temporary file could not be flushed to the disk"
            }
            WriteFailure::FolderInItsPlace => "a folder is where the file belongs",
            WriteFailure::CannotReplace(_) => "the file could not be replaced",
            WriteFailure::StayedInUse(_) => "the file stayed in use",
        }))
    }
}

impl std::error::Error for WriteFailure {}

impl From<WriteFailure> for io::Error {
    fn from(failure: WriteFailure) -> io::Error {
        io::Error::new(failure.kind(), failure)
    }
}

/// The system's error number of `e`, where it has one.
fn code_of(e: &io::Error) -> Option<u32> {
    e.raw_os_error().map(i32::cast_unsigned)
}

/// 128 random bits for a temporary file's name. Its job is to not repeat, not to be secret, and
/// `create_new` catches a repeat anyway.
fn random_bits() -> u128 {
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    h.write_u128(nanos);
    h.write_u32(std::process::id());
    h.write_u64(COUNT.fetch_add(1, Ordering::Relaxed));
    let high = h.finish();
    h.write_u8(1);
    let low = h.finish();
    (u128::from(high) << 64) | u128::from(low)
}

/// Makes `<file name>.<32 hex digits>.tmp` beside the file, a name a reader never takes for the
/// file, and returns it with the new file open.
fn create_temp(
    path: &Path,
    name: &std::ffi::OsStr,
    create: &CreateTemp,
) -> io::Result<(PathBuf, File)> {
    let mut last = io::Error::other("no temporary file name was free");
    for _ in 0..8 {
        let mut temp_name = name.to_os_string();
        temp_name.push(format!(".{:032x}.tmp", random_bits()));
        let temp = path.with_file_name(temp_name);
        match create(&temp) {
            Ok(f) => return Ok((temp, f)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

/// Replaces the file at `path` with `bytes`, atomically (state.md, Replacing a file): the whole
/// new content goes into `<file name>.<32 hex digits>.tmp` in the same folder, is flushed to the
/// disk, and is moved over the file in one rename (on Windows a POSIX rename, with `MoveFileExW`
/// only where the file system refuses those semantics). A reader sees the old file or the new
/// one, never part of either.
///
/// On Windows the file is opened for reading and closed once before the rename, within the same 5
/// seconds (state.md, Opening the file first).
///
/// A rename that fails because the file is in use (`ReplaceFailure::Held`: another process holds
/// it without sharing delete, a virus scanner holds it, or its deletion is pending) is tried again
/// every 50 milliseconds, and stops within 5 seconds, then fails with `ErrorKind::TimedOut` and
/// `the file stayed in use: <code>`. Any other failure of the rename fails at once with
/// `the file could not be replaced: <code>`, and a temporary file that could not be made, written or
/// flushed fails at once in words that say which, with the same `<code>` ([`WriteFailure`]):
/// `Windows error <n>` on Windows and `error <n>` elsewhere (`sys::describe_code`). A replace never
/// creates a folder (state.md, Replacing a file): a missing folder is an error and leaves nothing
/// behind, and the caller makes the folder first. The temporary file is deleted if anything fails
/// before the move, and a failed rename leaves none either.
pub fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_atomically_within(path, bytes, REPLACE_WAIT).map_err(io::Error::from)
}

/// Replaces the file at `path` with `bytes`, atomically, as [`write_atomically`] does, with the
/// wait the caller gives in place of its 5 seconds (state.md, Replacing a file: 10 seconds for the
/// host registry and the project list), and the failure as a [`WriteFailure`]. A rename that fails
/// because the file is in use is tried again every 50 milliseconds, and stops within `wait`, then
/// fails as [`WriteFailure::StayedInUse`]. Every other rule of [`write_atomically`] holds: any other
/// failure fails at once, a replace never creates a folder, and the temporary file is deleted if
/// anything fails before the move.
pub fn write_atomically_within(
    path: &Path,
    bytes: &[u8],
    wait: Duration,
) -> Result<(), WriteFailure> {
    replace_file(path, bytes, wait, RETRY_EVERY)
}

/// The one replace every writer of the crate goes through (state.md, Replacing a file), with the
/// caller's wait and gap between tries: 10 seconds and 20 milliseconds for the lease state file.
///
/// On Windows the file at `path` is opened for reading and closed once, before the first rename
/// (`sys::OPEN_FIRST`), within the same wait.
pub(crate) fn replace_file(
    path: &Path,
    bytes: &[u8],
    wait: Duration,
    every: Duration,
) -> Result<(), WriteFailure> {
    replace_file_with(
        path,
        bytes,
        wait,
        every,
        &mut sys::replace,
        &sys::create_temp_file,
        sys::OPEN_FIRST,
    )
}

/// The move over the file: `sys::replace`, or a stand-in in a test of the retry.
type Replace<'a> = dyn FnMut(&File, &Path, &Path) -> Result<(), ReplaceFailure> + 'a;

/// What makes the temporary file: `sys::create_temp_file`, or a creator that gives the new file
/// its access rules in its create call (the GitHub token file, state.md, A project's GitHub
/// token). It MUST fail with `ErrorKind::AlreadyExists` when the name is taken.
pub(crate) type CreateTemp = dyn Fn(&Path) -> io::Result<File>;

/// [`write_atomically`], with the temporary file made by `create` in place of
/// `sys::create_temp_file`. Every other rule of [`write_atomically`] holds, the temporary file's
/// deletion on a failure included.
#[cfg_attr(
    not(windows),
    expect(dead_code, reason = "A file is made owner-only on Windows alone")
)]
pub(crate) fn write_atomically_creating(
    path: &Path,
    bytes: &[u8],
    create: &CreateTemp,
) -> Result<(), WriteFailure> {
    replace_file_with(
        path,
        bytes,
        REPLACE_WAIT,
        RETRY_EVERY,
        &mut sys::replace,
        create,
        sys::OPEN_FIRST,
    )
}

/// Calls `open_first` for `path` on a thread of its own and waits until it has returned, or until
/// `wait` has passed. An open can wait on another program for as long as that program likes and
/// cannot be cut short, so it MUST NOT be made on the caller's thread, which holds a lock.
///
/// A thread that is late closes its handle when its open returns and touches nothing else. One that
/// cannot be started is passed over, since the rename says the same with no open before it.
fn open_within(path: &Path, wait: Duration, open_first: fn(&Path)) {
    let (done, returned) = std::sync::mpsc::channel();
    let target = path.to_path_buf();
    let started = std::thread::Builder::new()
        .name("agentspace-open-first".to_string())
        .spawn(move || {
            open_first(&target);
            // Nobody listens any more when the open was late.
            let _ = done.send(());
        });
    if started.is_ok() {
        let _ = returned.recv_timeout(wait);
    }
}

/// [`replace_file`] over `replace`, `create` and `open_first`, which a test passes in place of the
/// system's.
fn replace_file_with(
    path: &Path,
    bytes: &[u8],
    wait: Duration,
    every: Duration,
    replace: &mut Replace,
    create: &CreateTemp,
    open_first: Option<fn(&Path)>,
) -> Result<(), WriteFailure> {
    let name = path.file_name().ok_or(WriteFailure::NoFileName)?;
    let (temp, mut handle) = create_temp(path, name, create)
        .map_err(|e| WriteFailure::CannotMakeTemporary(code_of(&e)))?;
    // The handle is closed before the temporary file is deleted.
    let give_up = |handle: File, failure: WriteFailure| {
        drop(handle);
        let _ = fs::remove_file(&temp);
        Err(failure)
    };
    // Written and flushed to the disk first (`FlushFileBuffers` on Windows). The handle stays open
    // for the rename, which Windows does through it.
    if let Err(e) = handle.write_all(bytes) {
        return give_up(handle, WriteFailure::CannotWriteTemporary(code_of(&e)));
    }
    if let Err(e) = handle.sync_all() {
        return give_up(handle, WriteFailure::CannotFlushTemporary(code_of(&e)));
    }
    // The open's time is part of the wait. When it takes the whole of it, the rename is tried once.
    let start = Instant::now();
    if let Some(open_first) = open_first {
        open_within(path, wait, open_first);
    }
    loop {
        let Err(failure) = replace(&handle, &temp, path) else {
            return Ok(());
        };
        if path.is_dir() {
            // A folder at the path is not a held file, and waiting does not change it.
            return give_up(handle, WriteFailure::FolderInItsPlace);
        }
        match failure {
            ReplaceFailure::Other(code) => {
                return give_up(handle, WriteFailure::CannotReplace(code));
            }
            ReplaceFailure::Held(code) if start.elapsed() >= wait => {
                return give_up(handle, WriteFailure::StayedInUse(code));
            }
            ReplaceFailure::Held(_) => {}
        }
        std::thread::sleep(every.min(wait.saturating_sub(start.elapsed())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("agentspace-atomic-{tag}-{:x}", random_bits()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// [`replace_file_with`] over `replace`, with the system's own temporary file and no open first: a
    /// test of the retry counts tries within a short wait, and a scan of the file that the open
    /// waits for would take a part of it.
    fn replacing(
        path: &Path,
        bytes: &[u8],
        wait: Duration,
        every: Duration,
        replace: &mut Replace,
    ) -> Result<(), WriteFailure> {
        replace_file_with(
            path,
            bytes,
            wait,
            every,
            replace,
            &sys::create_temp_file,
            None,
        )
    }

    fn leftovers(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn a_new_file_is_written_with_exactly_the_bytes_and_no_temporary_file_stays() {
        let dir = folder("new");
        let file = dir.join("board-holder.json");
        write_atomically(&file, b"{\"a\":1}\n").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"{\"a\":1}\n");
        assert_eq!(leftovers(&dir), ["board-holder.json"]);
        let _ = fs::remove_dir_all(&dir);
    }

    // On Windows this test failed once: its first replace over x.json, right after `fs::write` had
    // created and closed it, was refused as in use for the whole 5 seconds of the write's retry
    // (100 tries), the last try with Windows error 5 (v1.10-T01's run 633, 2026-12-17: 1 in 89
    // recorded Windows results, 80 of them the runs of D183 W2). On 2026-12-28 the same refusal was
    // measured on Windows Server 2025 (#0636): the file was open by `System`, and in a folder that
    // Windows Defender was told to leave alone none was refused. The replace has opened the file for
    // reading first since then (`sys::OPEN_FIRST`). What run 633 itself met was not recorded.
    #[test]
    fn an_existing_file_is_replaced_whole() {
        let dir = folder("replace");
        let file = dir.join("x.json");
        fs::write(&file, b"a much longer old content\n").unwrap();
        write_atomically(&file, b"{}\n").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"{}\n");
        write_atomically(&file, b"").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"");
        assert_eq!(leftovers(&dir), ["x.json"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_folder_is_an_error_and_is_not_made() {
        let dir = folder("mkdir");
        let missing = dir.join("a");
        assert!(write_atomically(&missing.join("b").join("x.json"), b"1\n").is_err());
        assert!(!missing.exists());
        assert!(leftovers(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_at_the_path_fails_at_once_and_leaves_no_temporary_file() {
        let dir = folder("isdir");
        let file = dir.join("x.json");
        fs::create_dir(&file).unwrap();
        let start = Instant::now();
        assert!(write_atomically(&file, b"1\n").is_err());
        assert!(start.elapsed() < REPLACE_WAIT, "It waited");
        assert_eq!(leftovers(&dir), ["x.json"]);
        assert!(file.is_dir());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_where_the_folder_belongs_fails() {
        let dir = folder("underfile");
        let blocker = dir.join("blocker");
        fs::write(&blocker, b"x").unwrap();
        assert!(write_atomically(&blocker.join("x.json"), b"1\n").is_err());
        assert_eq!(leftovers(&dir), ["blocker"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_path_naming_no_file_fails() {
        assert!(write_atomically(Path::new("/"), b"1\n").is_err());
    }

    #[test]
    fn the_contract_retries_every_50_milliseconds_for_5_seconds() {
        // state.md, Replacing a file and The keeper's files.
        assert_eq!(REPLACE_WAIT, Duration::from_secs(5));
        assert_eq!(RETRY_EVERY, Duration::from_millis(50));
    }

    #[test]
    fn the_temporary_file_is_beside_the_file_named_for_it_and_whole_before_the_move() {
        let dir = folder("beside");
        let file = dir.join("board-holder.json");
        let mut seen: Option<(PathBuf, Vec<u8>)> = None;
        let mut replace = |h: &File, from: &Path, to: &Path| {
            seen = Some((from.to_path_buf(), fs::read(from).unwrap_or_default()));
            sys::replace(h, from, to)
        };
        replacing(
            &file,
            b"{\"pid\":1}\n",
            REPLACE_WAIT,
            RETRY_EVERY,
            &mut replace,
        )
        .unwrap();
        let (temp, content) = seen.unwrap();
        assert_eq!(temp.parent(), Some(dir.as_path()));
        let name = temp.file_name().unwrap().to_string_lossy().into_owned();
        let hex = name
            .strip_prefix("board-holder.json.")
            .and_then(|n| n.strip_suffix(".tmp"))
            .unwrap();
        assert_eq!(hex.len(), 32);
        assert!(
            hex.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        );
        assert_eq!(content, b"{\"pid\":1}\n");
        assert_eq!(leftovers(&dir), ["board-holder.json"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_held_file_is_tried_again_until_the_wait_ends_then_times_out_leaving_no_temporary_file() {
        let dir = folder("held");
        let file = dir.join("x.json");
        fs::write(&file, b"old").unwrap();
        let mut tried: Vec<Instant> = Vec::new();
        let mut held = |_: &File, _: &Path, _: &Path| {
            tried.push(Instant::now());
            Err(ReplaceFailure::Held(32))
        };
        let wait = Duration::from_secs(1);
        let every = Duration::from_millis(50);
        let began = Instant::now();
        let e = replacing(&file, b"new", wait, every, &mut held).unwrap_err();
        let whole = began.elapsed();
        assert_eq!(e, WriteFailure::StayedInUse(32));
        // Never before the wait has passed. A busy machine can stop the writer between any two steps, the
        // wait's start and the first try among them, so no other lower limit holds.
        assert!(whole >= wait, "{whole:?}");
        // From the first try, so that a slow disk under the temporary file is no part of it.
        let took = *tried.last().unwrap() - tried[0];
        assert!(took < Duration::from_secs(10), "{took:?}");
        // One try every 50 milliseconds: never more often, and more than one or two.
        let tries = tried.len();
        assert!((3..=22).contains(&tries), "{tries} tries");
        assert_eq!(fs::read(&file).unwrap(), b"old");
        assert_eq!(leftovers(&dir), ["x.json"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_passed_wait_is_the_one_honored_not_the_default_5_seconds() {
        let dir = folder("passedwait");
        let file = dir.join("x.json");
        fs::write(&file, b"old").unwrap();
        let mut held = |_: &File, _: &Path, _: &Path| Err(ReplaceFailure::Held(32));
        let wait = Duration::from_millis(300);
        let began = Instant::now();
        let e = replacing(&file, b"new", wait, RETRY_EVERY, &mut held).unwrap_err();
        let took = began.elapsed();
        assert_eq!(e, WriteFailure::StayedInUse(32));
        // Not stopped early, and not the 5 seconds `write_atomically` waits, with seconds of slack
        // for a loaded host.
        assert!(took >= wait, "{took:?}");
        assert!(took < Duration::from_secs(4), "{took:?}");
        assert_eq!(fs::read(&file).unwrap(), b"old");
        assert_eq!(leftovers(&dir), ["x.json"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_the_public_writer_honors_its_passed_wait() {
        let dir = folder("winwithin");
        let file = dir.join("hosts.json");
        fs::write(&file, b"old").unwrap();
        let held = hold_sharing_read(&file);
        let wait = Duration::from_millis(300);
        let began = Instant::now();
        let e = write_atomically_within(&file, b"new", wait).unwrap_err();
        let took = began.elapsed();
        drop(held);
        assert_eq!(e, WriteFailure::StayedInUse(32));
        assert!(took >= wait, "{took:?}");
        assert!(took < Duration::from_secs(4), "{took:?}");
        assert_eq!(fs::read(&file).unwrap(), b"old");
        assert_eq!(leftovers(&dir), ["hosts.json"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_hold_that_ends_during_the_wait_lets_the_write_through() {
        let dir = folder("released");
        let file = dir.join("x.json");
        fs::write(&file, b"old").unwrap();
        let mut tries = 0u32;
        let mut replace = |h: &File, from: &Path, to: &Path| {
            tries += 1;
            if tries < 3 {
                Err(ReplaceFailure::Held(32))
            } else {
                sys::replace(h, from, to)
            }
        };
        replacing(
            &file,
            b"new",
            Duration::from_secs(5),
            Duration::from_millis(10),
            &mut replace,
        )
        .unwrap();
        assert_eq!(tries, 3);
        assert_eq!(fs::read(&file).unwrap(), b"new");
        assert_eq!(leftovers(&dir), ["x.json"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn any_other_failure_fails_at_once_leaving_no_temporary_file() {
        let dir = folder("other");
        let file = dir.join("x.json");
        fs::write(&file, b"old").unwrap();
        let mut tries = 0u32;
        let mut other = |_: &File, _: &Path, _: &Path| {
            tries += 1;
            Err(ReplaceFailure::Other(2))
        };
        let began = Instant::now();
        let e = replacing(&file, b"new", REPLACE_WAIT, RETRY_EVERY, &mut other).unwrap_err();
        assert_eq!(e, WriteFailure::CannotReplace(2));
        assert_eq!(tries, 1);
        assert!(began.elapsed() < REPLACE_WAIT, "It waited");
        assert_eq!(fs::read(&file).unwrap(), b"old");
        assert_eq!(leftovers(&dir), ["x.json"]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A stand-in replace that always fails with `failure`, so a test sees the text it gives.
    fn failing_with(dir: &Path, failure: ReplaceFailure, wait: Duration) -> WriteFailure {
        let file = dir.join("x.json");
        fs::write(&file, b"old").unwrap();
        let mut replace = |_: &File, _: &Path, _: &Path| Err(failure);
        replacing(&file, b"new", wait, Duration::from_millis(10), &mut replace).unwrap_err()
    }

    #[cfg(windows)]
    #[test]
    fn a_failure_that_is_not_held_names_its_windows_error() {
        let dir = folder("othertext");
        let e = failing_with(&dir, ReplaceFailure::Other(2), REPLACE_WAIT);
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(
            e.to_string(),
            "the file could not be replaced: Windows error 2"
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_read_only_targets_access_denied_names_windows_error_5() {
        let dir = folder("readonlytext");
        let e = failing_with(&dir, ReplaceFailure::Other(5), REPLACE_WAIT);
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(
            e.to_string(),
            "the file could not be replaced: Windows error 5"
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_hold_that_outlasts_the_wait_names_its_windows_error() {
        let dir = folder("heldtext");
        let e = failing_with(&dir, ReplaceFailure::Held(32), Duration::from_millis(50));
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(e.to_string(), "the file stayed in use: Windows error 32");
    }

    #[cfg(windows)]
    #[test]
    fn a_pending_deletion_that_outlasts_the_wait_names_windows_error_5() {
        let dir = folder("pendingtext");
        let e = failing_with(&dir, ReplaceFailure::Held(5), Duration::from_millis(50));
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(e.to_string(), "the file stayed in use: Windows error 5");
    }

    /// The number alone on every system, never the system's own words for it.
    #[cfg(not(windows))]
    #[test]
    fn a_failure_names_the_systems_number_alone() {
        let dir = folder("othertext");
        let e = failing_with(&dir, ReplaceFailure::Other(2), REPLACE_WAIT);
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(e.to_string(), "the file could not be replaced: error 2");
    }

    #[test]
    fn every_step_says_which_it_was_and_the_systems_number() {
        let n = |code| sys::describe_code(code);
        for (failure, words) in [
            (
                WriteFailure::CannotMakeTemporary(Some(5)),
                format!("the temporary file could not be made: {}", n(5)),
            ),
            (
                WriteFailure::CannotWriteTemporary(Some(112)),
                format!("the temporary file could not be written: {}", n(112)),
            ),
            (
                WriteFailure::CannotFlushTemporary(Some(1)),
                format!(
                    "the temporary file could not be flushed to the disk: {}",
                    n(1)
                ),
            ),
            (
                WriteFailure::CannotReplace(5),
                format!("the file could not be replaced: {}", n(5)),
            ),
            (
                WriteFailure::StayedInUse(32),
                format!("the file stayed in use: {}", n(32)),
            ),
            (
                WriteFailure::CannotWriteTemporary(None),
                "the temporary file could not be written".to_string(),
            ),
            (
                WriteFailure::FolderInItsPlace,
                "a folder is where the file belongs".to_string(),
            ),
            (
                WriteFailure::NoFileName,
                "the path names no file".to_string(),
            ),
        ] {
            assert_eq!(failure.to_string(), words);
            // The keeper's writer gives the same words, through an `io::Error`.
            assert_eq!(io::Error::from(failure).to_string(), words);
        }
    }

    #[test]
    fn an_error_from_a_failure_keeps_its_kind() {
        let kind = |f: WriteFailure| io::Error::from(f).kind();
        assert_eq!(kind(WriteFailure::StayedInUse(32)), io::ErrorKind::TimedOut);
        assert_eq!(kind(WriteFailure::CannotReplace(5)), io::ErrorKind::Other);
        assert_eq!(kind(WriteFailure::NoFileName), io::ErrorKind::InvalidInput);
        assert_eq!(
            kind(WriteFailure::CannotMakeTemporary(Some(2))),
            io::ErrorKind::NotFound
        );
    }

    /// A temporary file that cannot be made is a failure of its own, at once, with the system's
    /// number, and the move is never tried.
    #[test]
    fn a_temporary_file_that_cannot_be_made_says_so_with_its_number() {
        let dir = folder("nomake");
        let file = dir.join("x.json");
        fs::write(&file, b"old").unwrap();
        let refused = |_: &Path| Err(io::Error::from_raw_os_error(5));
        let mut moves = 0u32;
        let mut replace = |h: &File, from: &Path, to: &Path| {
            moves += 1;
            sys::replace(h, from, to)
        };
        let e = replace_file_with(
            &file,
            b"new",
            REPLACE_WAIT,
            RETRY_EVERY,
            &mut replace,
            &refused,
            sys::OPEN_FIRST,
        )
        .unwrap_err();
        let kept = fs::read(&file).unwrap();
        let left = leftovers(&dir);
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(e, WriteFailure::CannotMakeTemporary(Some(5)));
        assert_eq!((moves, kept), (0, b"old".to_vec()));
        assert_eq!(left, ["x.json"]);
    }

    /// A handle that cannot be written to gives the write's own refusal: here one opened for
    /// reading alone. The temporary file it stands for is removed.
    #[test]
    fn a_temporary_file_that_cannot_be_written_says_so_with_its_number() {
        let dir = folder("nowrite");
        let file = dir.join("x.json");
        let read_only_handle = |temp: &Path| {
            fs::write(temp, b"")?;
            File::open(temp)
        };
        let e = replace_file_with(
            &file,
            b"new",
            REPLACE_WAIT,
            RETRY_EVERY,
            &mut sys::replace,
            &read_only_handle,
            sys::OPEN_FIRST,
        )
        .unwrap_err();
        let left = leftovers(&dir);
        let _ = fs::remove_dir_all(&dir);
        // Access denied on Windows, a bad file descriptor elsewhere.
        let code = if cfg!(windows) { 5 } else { 9 };
        assert_eq!(e, WriteFailure::CannotWriteTemporary(Some(code)));
        assert!(left.is_empty(), "{left:?}");
    }

    /// An open that takes far longer than the wait it is given.
    fn endless(_: &Path) {
        std::thread::sleep(Duration::from_secs(20));
    }

    /// The open's time is part of the wait: with an open that does not come back, the rename is
    /// tried once when the wait ends, and a refusal then is the end.
    #[test]
    fn an_open_that_outlasts_the_wait_is_left_and_the_rename_is_tried_once() {
        let dir = folder("openlate");
        let file = dir.join("x.json");
        fs::write(&file, b"old").unwrap();
        let mut tries = 0u32;
        let mut held = |_: &File, _: &Path, _: &Path| {
            tries += 1;
            Err(ReplaceFailure::Held(5))
        };
        let wait = Duration::from_millis(300);
        let began = Instant::now();
        let e = replace_file_with(
            &file,
            b"new",
            wait,
            RETRY_EVERY,
            &mut held,
            &sys::create_temp_file,
            Some(endless),
        )
        .unwrap_err();
        let took = began.elapsed();
        let (kept, left) = (fs::read(&file).unwrap(), leftovers(&dir));
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(e, WriteFailure::StayedInUse(5));
        assert_eq!(tries, 1);
        assert!(took >= wait, "{took:?}");
        assert!(took < Duration::from_secs(15), "{took:?}");
        assert_eq!(kept, b"old");
        assert_eq!(left, ["x.json"]);
    }

    #[test]
    fn a_rename_that_goes_through_after_a_late_open_is_a_write() {
        let dir = folder("openlateok");
        let file = dir.join("x.json");
        fs::write(&file, b"old").unwrap();
        let written = replace_file_with(
            &file,
            b"new",
            Duration::from_millis(100),
            RETRY_EVERY,
            &mut sys::replace,
            &sys::create_temp_file,
            Some(endless),
        );
        let now = fs::read(&file).unwrap();
        let _ = fs::remove_dir_all(&dir);
        assert_eq!((written, now), (Ok(()), b"new".to_vec()));
    }

    /// The target is what is opened, once, and the open has returned before the first rename.
    #[test]
    fn the_target_is_opened_once_before_the_first_rename_and_not_again() {
        use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
        static OPENED: AtomicU32 = AtomicU32::new(0);
        fn open(path: &Path) {
            std::thread::sleep(Duration::from_millis(50));
            assert_eq!(path.file_name(), Some(std::ffi::OsStr::new("x.json")));
            OPENED.fetch_add(1, SeqCst);
        }
        let dir = folder("openonce");
        let file = dir.join("x.json");
        fs::write(&file, b"old").unwrap();
        let mut seen: Vec<u32> = Vec::new();
        let mut replace = |h: &File, from: &Path, to: &Path| {
            seen.push(OPENED.load(SeqCst));
            if seen.len() < 3 {
                Err(ReplaceFailure::Held(5))
            } else {
                sys::replace(h, from, to)
            }
        };
        let written = replace_file_with(
            &file,
            b"new",
            Duration::from_secs(60),
            Duration::from_millis(10),
            &mut replace,
            &sys::create_temp_file,
            Some(open),
        );
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(written, Ok(()));
        assert_eq!(seen, [1, 1, 1]);
        assert_eq!(OPENED.load(SeqCst), 1);
    }

    #[test]
    fn the_file_is_opened_first_on_windows_alone() {
        assert_eq!(sys::OPEN_FIRST.is_some(), cfg!(windows));
    }

    #[test]
    fn the_temporary_name_is_32_hex_digits_between_the_file_name_and_tmp() {
        let dir = folder("tempname");
        let file = dir.join("leases.json");
        let name = file.file_name().unwrap();
        let (one, a) = create_temp(&file, name, &sys::create_temp_file).unwrap();
        let (two, b) = create_temp(&file, name, &sys::create_temp_file).unwrap();
        let text = one.file_name().unwrap().to_string_lossy().into_owned();
        drop((a, b));
        let _ = fs::remove_dir_all(&dir);
        let hex = text
            .strip_prefix("leases.json.")
            .and_then(|n| n.strip_suffix(".tmp"))
            .unwrap();
        assert_eq!(hex.len(), 32);
        assert!(
            hex.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        );
        assert_ne!(one, two);
    }

    #[test]
    fn a_held_failure_of_access_denied_is_tried_again() {
        let dir = folder("heldfive");
        let file = dir.join("x.json");
        fs::write(&file, b"old").unwrap();
        let mut tries = 0u32;
        let mut replace = |h: &File, from: &Path, to: &Path| {
            tries += 1;
            if tries < 3 {
                Err(ReplaceFailure::Held(5))
            } else {
                sys::replace(h, from, to)
            }
        };
        let written = replacing(
            &file,
            b"new",
            Duration::from_secs(5),
            Duration::from_millis(10),
            &mut replace,
        );
        let _ = fs::remove_dir_all(&dir);
        assert_eq!((written.is_ok(), tries), (true, 3));
    }

    /// Opens `path` the way a process that shares only read would (the prototype's keeper
    /// readers), which blocks a rename over it.
    #[cfg(windows)]
    fn hold_sharing_read(path: &Path) -> File {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(path)
            .unwrap()
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_a_file_held_without_sharing_delete_times_out_within_5_seconds() {
        let dir = folder("winheld");
        let file = dir.join("board-holder.json");
        fs::write(&file, b"old").unwrap();
        let held = hold_sharing_read(&file);
        let began = Instant::now();
        let e = write_atomically(&file, b"new").unwrap_err();
        let took = began.elapsed();
        drop(held);
        assert_eq!(e.kind(), io::ErrorKind::TimedOut, "{e:?}");
        assert!(took >= Duration::from_millis(4900), "{took:?}");
        assert!(took < Duration::from_millis(6500), "{took:?}");
        assert_eq!(fs::read(&file).unwrap(), b"old");
        assert_eq!(leftovers(&dir), ["board-holder.json"]);
        write_atomically(&file, b"new").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"new");
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_a_hold_that_ends_during_the_wait_lets_the_write_through() {
        let dir = folder("winreleased");
        let file = dir.join("board-holder.json");
        fs::write(&file, b"old").unwrap();
        let held = hold_sharing_read(&file);
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(held);
        });
        let began = Instant::now();
        write_atomically(&file, b"new").unwrap();
        let took = began.elapsed();
        releaser.join().unwrap();
        assert!(took >= Duration::from_millis(250), "{took:?}");
        assert_eq!(fs::read(&file).unwrap(), b"new");
        assert_eq!(leftovers(&dir), ["board-holder.json"]);
        let _ = fs::remove_dir_all(&dir);
    }
}
