//! The host registry on the disk: its read, its lock and its atomic write (docs/state.md, The host
//! registry, The host registry lock and Replacing a file).

use crate::error::{Failure, HostsError};
use crate::folder;
use crate::key::HostKey;
use crate::model::{Fingerprint, Host, Hosts, is_normalized_project, parse, serialize};
use crate::paths::{agentspace_dir, hosts_lock_path, hosts_path};
use crate::sys::{self, OpenFailure};
use agentspace_state::WriteFailure;
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::time::{Duration, Instant};

use std::path::Path;

/// How long a taker waits for the host registry lock (docs/state.md, The host registry lock): 30
/// seconds, and a taker MUST NOT wait longer.
const LOCK_WAIT: Duration = Duration::from_secs(30);
/// The gap between tries; a rewrite MAY pick its own.
const RETRY_EVERY: Duration = Duration::from_millis(20);
/// How long a replace of the host registry that finds the file held is tried again: 10 seconds,
/// and a writer MUST stop within it (docs/state.md, Replacing a file).
pub(crate) const REPLACE_WAIT: Duration = Duration::from_secs(10);

/// The host registry lock, held until this is dropped. The operating system lets the lock go
/// however the process ends, so a crashed command never leaves it held for good. It is free once
/// the handle closes, and on Unix once no child the process forked still has its duplicate of the
/// descriptor (see `lock`).
pub struct HostsLock {
    _file: File,
}

/// Prints the type's name alone: the file's own `Debug` carries its full path, which MUST NOT reach
/// a log or a failed assertion. The type has no `Display`.
impl std::fmt::Debug for HostsLock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HostsLock { .. }")
    }
}

/// Takes the host registry lock: `<home>\.agentspace\hosts.lock`, with `.agentspace` made first
/// when missing, opened for reading and writing. On Windows it is held with no sharing (share mode
/// 0), so no other open of the file to read, write or delete succeeds, and no program the process
/// starts holds it. On Unix it is held with an exclusive `flock`, which is advisory: it stops
/// another taker of the lock, not another open of the file. On Unix a child also has a duplicate of
/// the descriptor, and so the lock, from its fork until it execs or exits (see `open_lock` in
/// `sys`). A taker that finds it held keeps trying for up to 30 seconds, and then the registry is
/// `Busy`. Any other failure to open it, such as access denied or a folder at its path, is an error
/// at once and is never reported as busy.
pub fn lock(home: &Path) -> Result<HostsLock, HostsError> {
    lock_waiting(home, LOCK_WAIT)
}

/// Tries the host registry lock once, without waiting: `Some(lock)` when this call has it, and
/// `None` when another process or handle holds it. It is what `get`'s `check_pending` uses, which
/// starts nothing when the lock is held (docs/state.md, The host registry lock). Any other failure
/// to open it, such as access denied or a folder at its path, is an error at once, as `lock` gives
/// it, and is never reported as a held lock.
///
/// Added at review (architect, 2026-11-20, for v0.07-T02: accepted into the pin).
pub fn try_lock(home: &Path) -> Result<Option<HostsLock>, HostsError> {
    match lock_waiting(home, Duration::ZERO) {
        Ok(held) => Ok(Some(held)),
        Err(HostsError::Busy) => Ok(None),
        Err(other) => Err(other),
    }
}

fn lock_waiting(home: &Path, wait: Duration) -> Result<HostsLock, HostsError> {
    let file = take_lock(&agentspace_dir(home), &hosts_lock_path(home), wait)?;
    Ok(HostsLock { _file: file })
}

/// Serializes a project's snapshot count and changes without holding the
/// global registry lock during AWS or SSH calls (D261 G9).
pub struct CopiesLock {
    _file: File,
}

/// The project name MUST be normalized before it can be part of the lock path.
pub fn lock_copies(state_dir: &Path, project: &str) -> Result<CopiesLock, HostsError> {
    if !is_normalized_project(project) {
        return Err(HostsError::CannotLock(Failure::CannotOpenLock));
    }
    let path = state_dir.join(format!("copies-{project}.lock"));
    let file = take_lock(state_dir, &path, LOCK_WAIT)?;
    Ok(CopiesLock { _file: file })
}

fn take_lock(dir: &Path, path: &Path, wait: Duration) -> Result<File, HostsError> {
    folder::ensure(dir).map_err(HostsError::CannotLock)?;
    let start = Instant::now();
    loop {
        match sys::open_lock(path, true) {
            Ok(file) => return Ok(file),
            Err(OpenFailure::Held) => {
                let elapsed = start.elapsed();
                if elapsed >= wait {
                    return Err(HostsError::Busy);
                }
                std::thread::sleep(RETRY_EVERY.min(wait - elapsed));
            }
            Err(OpenFailure::Missing | OpenFailure::Other) => {
                return Err(HostsError::CannotLock(Failure::CannotOpenLock));
            }
        }
    }
}

/// Reads `<home>\.agentspace\hosts.json`, sharing read, write and delete, so that it never blocks a
/// writer's rename and sees the old file or the new one. It takes no lock and writes nothing.
///
/// A missing file, and a missing `.agentspace`, read as a registry with no records,
/// `{"version":0,"hosts":[]}` (D128, which ends D45's seed). Only a missing file does, and reading
/// never creates it. Something at the path that is not a file, a file that cannot be opened or
/// read, and a file that is not valid are each an error, never a missing file (docs/state.md).
///
/// **This is the read a change starts from**: a writer that finds no file starts from that empty
/// document, makes its change and writes the whole document (docs/state.md, "A missing file").
pub fn read(home: &Path) -> Result<Hosts, HostsError> {
    Ok(load(home)?.unwrap_or_default())
}

/// The registry as the disk holds it: `None` when there is no file, which only a missing file
/// gives. `read` reads that as a registry with no records.
fn load(home: &Path) -> Result<Option<Hosts>, HostsError> {
    if folder::is_blocked(&agentspace_dir(home)) {
        return Err(HostsError::Unreadable(Failure::FolderIsAFile));
    }
    let path = hosts_path(home);
    let unreadable = |why: Failure| HostsError::Unreadable(why);
    let mut file = match agentspace_state::open_state(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(_) if path.is_dir() => return Err(unreadable(Failure::NotAFile)),
        Err(_) => return Err(unreadable(Failure::CannotOpen)),
    };
    // Where a folder can be opened, as on other systems, the handle says so.
    if file.metadata().is_ok_and(|m| m.is_dir()) {
        return Err(unreadable(Failure::NotAFile));
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|_| unreadable(Failure::CannotRead))?;
    parse(&bytes).map(Some).map_err(HostsError::NotValid)
}

/// Writes `<home>\.agentspace\hosts.json` atomically, through `hosts.json.<hex>.tmp` in the same
/// folder, flushed before the rename, by agentspace-state's `write_atomically_within`, which tries
/// a rename that finds the file held again for 10 seconds (`REPLACE_WAIT`). A replace that fails
/// says which step it was and the system's error number (`Failure::CannotWrite`). A change that
/// would not be valid is refused before anything is written. `.agentspace` is made first when
/// missing. `_held` is the proof that the caller holds the lock; it is not checked against `home`.
///
/// The writer MUST hold the lock from before it read the file until after this returns, and MUST
/// change only the record or records its change is about (docs/state.md): a caller that found no
/// file starts from the registry with no records, which `read` gives.
pub fn write(home: &Path, hosts: &Hosts, held: &HostsLock) -> Result<(), HostsError> {
    write_with(
        home,
        hosts,
        held,
        &mut agentspace_state::write_atomically_within,
    )
}

/// The replace `write` makes: agentspace-state's `write_atomically_within`, or a stand-in in a test.
pub(crate) type Writer<'a> = dyn FnMut(&Path, &[u8], Duration) -> Result<(), WriteFailure> + 'a;

/// `write` over `writer`, which a test passes in place of agentspace-state's, so that the wait
/// `write` gives it can be seen. `writer` is called with the path, the bytes and the wait.
fn write_with(
    home: &Path,
    hosts: &Hosts,
    _held: &HostsLock,
    writer: &mut Writer,
) -> Result<(), HostsError> {
    let bytes =
        serialize(hosts).map_err(|why| HostsError::Unwritable(Failure::ChangeNotValid(why)))?;
    folder::ensure(&agentspace_dir(home)).map_err(HostsError::Unwritable)?;
    writer(&hosts_path(home), &bytes, REPLACE_WAIT)
        .map_err(|why| HostsError::Unwritable(Failure::from(why)))
}

/// Sets or removes a host's `instance_type`, and nothing else of any record (docs/state.md, "The
/// instance type"; D67, D71; pins P11, P26 and P30): `Some(type)` sets it and `None` removes it. It
/// takes the host registry lock, waiting for up to 30 seconds (`Busy` when that runs out),
/// re-reads the file under it, changes that record's member, writes the whole document as `write`
/// does and releases the lock after the rename, so it never holds the lock across a call to AWS.
///
/// `None` is step 1 of a run's deploy step and of a person's `deploy -InstanceType`: the type is
/// removed before the stack changes. With a file whose record already holds the value, nothing is
/// written. A project with no record, which every project is when there is no file (D128), fails
/// with `Unwritable(NoSuchRecord)` and nothing is written, since no operator command adds a record;
/// a `project` that is not normalized is
/// `BadProject`; and a type that does not match the member's form is refused as every invalid
/// change is, with nothing written.
pub fn set_instance_type(
    home: &Path,
    project: &str,
    instance_type: Option<&str>,
) -> Result<(), HostsError> {
    if !is_normalized_project(project) {
        return Err(HostsError::BadProject);
    }
    set_instance_type_keyed(home, &HostKey::linux_arm64(project), instance_type)
}

/// [`set_instance_type`] for the host `key`: the record whose project and platform are the key's
/// (D91). A key that is not valid ([`HostKey::is_valid`]) is `BadProject`, and a key with no record
/// is `Unwritable(NoSuchRecord)`, each writing nothing.
pub fn set_instance_type_keyed(
    home: &Path,
    key: &HostKey,
    instance_type: Option<&str>,
) -> Result<(), HostsError> {
    change_record(home, key, LOCK_WAIT, |h| {
        h.instance_type = instance_type.map(str::to_string);
    })
}

/// Sets or removes a host's `instance_id` and `instance_type` together, in one write, and nothing
/// else of any record (docs/state.md, "The instance type", steps 2 and 4; pins P11, P23 and P30),
/// under the host registry lock as `set_instance_type` is. `None` removes a member and `Some` sets
/// it:
/// - `(None, None)` is step 2, once `cloudformation deploy` has succeeded: both removed.
/// - `(Some(id), Some(type))` is step 4, the read-back: both written in one write.
/// - `(Some(id), None)` is a read-back whose `InstanceType` is missing or malformed: the ID alone,
///   and the record left with no type.
///
/// The rules for a missing file, a project with no record and an invalid value are
/// `set_instance_type`'s. It writes no `instance_type` it was not given.
pub fn set_instance(
    home: &Path,
    project: &str,
    instance_id: Option<&str>,
    instance_type: Option<&str>,
) -> Result<(), HostsError> {
    if !is_normalized_project(project) {
        return Err(HostsError::BadProject);
    }
    set_instance_keyed(
        home,
        &HostKey::linux_arm64(project),
        instance_id,
        instance_type,
    )
}

/// [`set_instance`] for the host `key`, under the rules [`set_instance_type_keyed`] gives a key.
pub fn set_instance_keyed(
    home: &Path,
    key: &HostKey,
    instance_id: Option<&str>,
    instance_type: Option<&str>,
) -> Result<(), HostsError> {
    change_record(home, key, LOCK_WAIT, |h| {
        h.instance_id = instance_id.map(str::to_string);
        h.instance_type = instance_type.map(str::to_string);
    })
}

/// Sets a host's `last_success_at` to `at`, and nothing else of any record (docs/state.md, "The
/// last success", "Who writes it, and when"; D77, D81; pins P23 and P24): the run's record, at its
/// end, that it succeeded. It takes the host registry lock, waiting for up to 30 seconds (`Busy`
/// when that runs out), re-reads the file under it, sets that record's member and writes the whole
/// document as `write` does, releasing the lock after the rename, as `set_instance_type` does.
///
/// It and [`set_full_run_keyed`] are the only calls that write the member: the writes that set
/// `last_attempt_at` remove it in their own write (pin P24), and no other writer adds, changes or
/// removes it. With a file whose
/// record already holds `at`, nothing is written. A project with no record, which every project is
/// when there is no file (D128), fails with
/// `Unwritable(NoSuchRecord)` and nothing is written; a `project` that is not normalized is
/// `BadProject`; and an `at` that is not the contract's time form, or names no real instant, is
/// refused as every invalid change is (`Unwritable(ChangeNotValid)`), with nothing written.
pub fn set_last_success_at(home: &Path, project: &str, at: &str) -> Result<(), HostsError> {
    if !is_normalized_project(project) {
        return Err(HostsError::BadProject);
    }
    set_last_success_at_keyed(home, &HostKey::linux_arm64(project), at)
}

/// [`set_last_success_at`] for the host `key`, under the rules [`set_instance_type_keyed`] gives a
/// key.
pub fn set_last_success_at_keyed(home: &Path, key: &HostKey, at: &str) -> Result<(), HostsError> {
    change_record(home, key, LOCK_WAIT, |h| {
        h.last_success_at = Some(at.to_string());
    })
}

/// Sets a host's `last_success_at`, `full_run_at` and `fingerprint` together, in one write, and
/// nothing else of any record (docs/state.md, The host registry, "Who writes it"; D162 Q2): the end
/// of a full provisioning run that succeeded by D77 and whose set-up logged `setup done`. `at` is
/// both times, the same string, and `fingerprint` the one the run computed at its start. It takes
/// the host registry lock as [`set_last_success_at_keyed`] does, and its rules for a missing file,
/// a key with no record and an invalid value are that function's: a fingerprint whose part is not
/// of its form is refused as every invalid change is, with nothing written.
pub fn set_full_run_keyed(
    home: &Path,
    key: &HostKey,
    at: &str,
    fingerprint: &Fingerprint,
) -> Result<(), HostsError> {
    change_record(home, key, LOCK_WAIT, |h| {
        h.last_success_at = Some(at.to_string());
        h.full_run_at = Some(at.to_string());
        h.fingerprint = Some(fingerprint.clone());
    })
}

/// Sets a host's `full_run_at` to `at` and its `fingerprint` together, in one write, and nothing else of any
/// record (docs/state.md, The host registry, "Who writes it"; D162 Q2 as D217 K6 changes it): the end of a
/// full provisioning run that did all its own work and left only leases that wait for a disk. Its
/// `last_success_at` stays as it is, so the next run is due as after a failure, and MAY be a quick start.
/// Its rules are [`set_full_run_keyed`]'s.
pub fn set_full_run_alone_keyed(
    home: &Path,
    key: &HostKey,
    at: &str,
    fingerprint: &Fingerprint,
) -> Result<(), HostsError> {
    change_record(home, key, LOCK_WAIT, |h| {
        h.full_run_at = Some(at.to_string());
        h.fingerprint = Some(fingerprint.clone());
    })
}

/// Removes a host's `full_run_at` and `fingerprint`, and with `and_instance_type` its
/// `instance_type` too, in one write, and nothing else of any record (docs/state.md, The host
/// registry, "Who writes it"; D162 Q2): step 4.2 of a provisioning run, which removes all three,
/// and the first record write of a person's `deploy`, which removes the type only when it passes
/// one, and is made only when it passes one or the record holds either member (D162 R1). It takes the host registry lock as [`set_instance_type_keyed`] does, under the same rules;
/// a record that holds none of them is left as it is, and nothing is written.
pub fn remove_full_run_keyed(
    home: &Path,
    key: &HostKey,
    and_instance_type: bool,
) -> Result<(), HostsError> {
    change_record(home, key, LOCK_WAIT, |h| {
        h.full_run_at = None;
        h.fingerprint = None;
        if and_instance_type {
            h.instance_type = None;
        }
    })
}

/// The change every setter makes: take the lock, re-read the file under it, apply `change` to the
/// one record of the host `key`, and write. The start is the file, or with no file the registry
/// with no records, in which no key has a record, so a setter given no file writes nothing and
/// fails with `Unwritable(NoSuchRecord)` (D128). A file that exists and does not change is left
/// alone. The record's identity is kept as read (pin P16, D259 H5).
fn change_record(
    home: &Path,
    key: &HostKey,
    wait: Duration,
    change: impl FnOnce(&mut Host),
) -> Result<(), HostsError> {
    if !key.is_valid() {
        return Err(HostsError::BadProject);
    }
    let held = lock_waiting(home, wait)?;
    let found = load(home)?;
    let file_existed = found.is_some();
    let mut hosts = found.unwrap_or_default();
    let before = hosts.clone();
    let record = hosts
        .hosts
        .iter_mut()
        .find(|h| h.is_for(key))
        .ok_or(HostsError::Unwritable(Failure::NoSuchRecord))?;
    let platform = record.platform.clone();
    let host = record.host.clone();
    change(record);
    record.platform = platform;
    record.host = host;
    if file_existed && hosts == before {
        return Ok(());
    }
    write(home, &hosts, &held)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Invalid;
    use crate::model::HostState;
    use std::fs;

    fn home() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn a_copy_excludes_only_a_change_for_the_same_project() {
        let dir = home();
        let _held = lock_copies(dir.path(), "one").unwrap();
        let _other = lock_copies(dir.path(), "two").unwrap();
        let _registry = lock(dir.path()).unwrap();
        let path = dir.path().join("copies-one.lock");
        assert!(matches!(
            take_lock(dir.path(), &path, Duration::ZERO),
            Err(HostsError::Busy)
        ));
        assert!(lock_copies(dir.path(), "../one").is_err());
    }

    /// swimcoach's record alone.
    fn one() -> Hosts {
        Hosts {
            hosts: vec![Host {
                last_success_at: None,
                full_run_at: None,
                fingerprint: None,
                platform: None,
                host: None,
                region: None,
                project: "swimcoach".to_string(),
                stack: "agentspace-host-swimcoach".to_string(),
                state: HostState::Ready,
                instance_id: None,
                instance_type: None,
                last_attempt_at: None,
            }],
        }
    }

    /// On Windows a file that is being replaced is not there for a moment, with the writer's temporary file
    /// beside it: a file that could not be read, and never a registry with no hosts.
    #[test]
    fn a_registry_that_is_being_replaced_is_never_one_with_no_hosts() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir(agentspace_dir(t.path())).unwrap();
        let temporary =
            agentspace_dir(t.path()).join("hosts.json.0123456789abcdef0123456789abcdef.tmp");
        fs::write(&temporary, b"{}").unwrap();
        assert_eq!(
            read(t.path()).unwrap_err(),
            HostsError::Unreadable(Failure::CannotOpen)
        );
        fs::remove_file(temporary).unwrap();
        assert!(read(t.path()).unwrap().hosts.is_empty());
    }

    #[test]
    fn the_registrys_replace_wait_is_ten_seconds() {
        // docs/state.md, Replacing a file: 10 seconds for the host registry.
        assert_eq!(REPLACE_WAIT, Duration::from_secs(10));
    }

    #[test]
    fn write_passes_the_registrys_replace_wait_to_the_writer() {
        let t = home();
        let held = lock(t.path()).unwrap();
        let mut seen: Vec<(std::path::PathBuf, Duration)> = Vec::new();
        let mut recording = |path: &Path, _bytes: &[u8], wait: Duration| {
            seen.push((path.to_path_buf(), wait));
            Ok(())
        };
        write_with(t.path(), &one(), &held, &mut recording).unwrap();
        drop(held);
        assert_eq!(seen, [(hosts_path(t.path()), Duration::from_secs(10))]);
    }

    #[test]
    fn the_wait_ceiling_is_thirty_seconds_and_lock_uses_it() {
        assert_eq!(LOCK_WAIT, Duration::from_secs(30));
        // `lock` MUST wait through `LOCK_WAIT` and no other value: its source says so.
        let source = include_str!("registry.rs");
        let body = source
            .split("pub fn lock(home: &Path)")
            .nth(1)
            .and_then(|rest| rest.split('}').next())
            .unwrap();
        let needle = format!("lock_waiting(home, {})", "LOCK_WAIT");
        assert!(body.contains(&needle), "`lock` MUST wait through LOCK_WAIT");
    }

    /// Every setter waits for the lock as `lock` does, for up to 30 seconds and no longer
    /// (docs/state.md, The host registry lock). A test of the full wait would take 30 seconds, so
    /// their source is checked to pass `LOCK_WAIT` and no other value, as `lock`'s is above.
    #[test]
    fn the_setters_wait_through_the_thirty_second_ceiling() {
        let source = include_str!("registry.rs");
        let needle = format!("change_record(home, key, {}, ", "LOCK_WAIT");
        // The project-only setters call these, and nothing else changes a record (v0.12, D91).
        for setter in [
            "pub fn set_instance_type_keyed(",
            "pub fn set_instance_keyed(",
            "pub fn set_last_success_at_keyed(",
            "pub fn set_full_run_keyed(",
            "pub fn set_full_run_alone_keyed(",
            "pub fn remove_full_run_keyed(",
        ] {
            let body = source
                .split(setter)
                .nth(1)
                .and_then(|rest| rest.split("\n}\n").next())
                .unwrap();
            assert!(
                body.contains(&needle),
                "{setter} MUST wait through LOCK_WAIT"
            );
        }
    }

    #[test]
    fn try_lock_gives_some_when_free_and_none_at_once_when_held() {
        let t = home();
        let first = try_lock(t.path()).unwrap();
        assert!(first.is_some());
        assert!(hosts_lock_path(t.path()).is_file());
        // Held by this handle: another thread's try gives none, without waiting.
        let path = t.path().to_path_buf();
        let began = Instant::now();
        let second = std::thread::spawn(move || try_lock(&path).map(|l| l.is_some()))
            .join()
            .unwrap();
        assert_eq!(second, Ok(false));
        // A try that waited would take the whole `LOCK_WAIT`, so half of it tells the two apart
        // however loaded the machine is (#0189: a 500 ms bound failed beside a parallel build).
        assert!(began.elapsed() < LOCK_WAIT / 2);
        drop(first);
        assert!(try_lock(t.path()).unwrap().is_some());
    }

    #[test]
    fn try_lock_with_a_folder_at_the_lock_is_an_error_not_none() {
        let t = home();
        fs::create_dir_all(hosts_lock_path(t.path())).unwrap();
        assert_eq!(
            try_lock(t.path()).map(|l| l.is_some()),
            Err(HostsError::CannotLock(Failure::CannotOpenLock))
        );
        let t = home();
        fs::write(agentspace_dir(t.path()), b"x").unwrap();
        assert_eq!(
            try_lock(t.path()).map(|l| l.is_some()),
            Err(HostsError::CannotLock(Failure::FolderIsAFile))
        );
    }

    #[test]
    fn debug_prints_the_name_and_no_path() {
        let t = home();
        let held = lock(t.path()).unwrap();
        let shown = format!("{held:?}");
        assert!(!shown.contains(std::path::MAIN_SEPARATOR));
        assert!(!shown.contains('/'));
        let temp_name = t.path().file_name().unwrap().to_string_lossy().into_owned();
        assert!(!shown.contains(&temp_name));
        assert!(!shown.contains("hosts.lock"));
    }

    fn short() -> Duration {
        Duration::from_millis(300)
    }

    fn added() -> Hosts {
        let mut h = one();
        h.hosts.push(Host {
            last_success_at: None,
            full_run_at: None,
            fingerprint: None,
            platform: None,
            host: None,
            region: None,
            project: "agentspace".to_string(),
            stack: "agentspace-host-agentspace".to_string(),
            state: HostState::Creating,
            instance_id: None,
            instance_type: None,
            last_attempt_at: Some("2026-11-20T19:05:42Z".to_string()),
        });
        h
    }

    fn leftovers(home: &Path) -> Vec<String> {
        fs::read_dir(agentspace_dir(home))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn a_missing_file_or_folder_reads_as_no_records_and_nothing_is_written() {
        // D128: a missing file reads as `{"version":0,"hosts":[]}`, with no record.
        let t = home();
        assert_eq!(read(t.path()).unwrap(), Hosts::default());
        assert!(read(t.path()).unwrap().hosts.is_empty());
        assert!(!agentspace_dir(t.path()).exists());
        fs::create_dir_all(agentspace_dir(t.path())).unwrap();
        assert_eq!(read(t.path()).unwrap(), Hosts::default());
        assert!(leftovers(t.path()).is_empty());
    }

    #[test]
    fn the_first_change_writes_the_empty_document_with_it_and_a_second_read_sees_the_change() {
        let t = home();
        let held = lock(t.path()).unwrap();
        let mut hosts = read(t.path()).unwrap();
        hosts.hosts.push(added().hosts.remove(1));
        write(t.path(), &hosts, &held).unwrap();
        drop(held);
        let read_back = read(t.path()).unwrap();
        assert_eq!(read_back.hosts.len(), 1);
        assert_eq!(read_back.hosts[0], added().hosts[1]);
        let mut names = leftovers(t.path());
        names.sort();
        assert_eq!(
            names,
            ["hosts.json", "hosts.lock"],
            "No temporary file is left"
        );
        let bytes = fs::read(hosts_path(t.path())).unwrap();
        assert_eq!(bytes, serialize(&read_back).unwrap());
        assert!(!String::from_utf8(bytes).unwrap().contains("swimcoach"));
    }

    #[test]
    fn a_change_that_would_not_be_valid_is_not_written() {
        let t = home();
        let held = lock(t.path()).unwrap();
        let mut hosts = added();
        hosts.hosts.push(hosts.hosts[1].clone());
        assert_eq!(
            write(t.path(), &hosts, &held),
            Err(HostsError::Unwritable(Failure::ChangeNotValid(
                Invalid::RepeatedProject
            )))
        );
        assert!(!hosts_path(t.path()).exists());
    }

    #[test]
    fn a_file_that_is_not_valid_is_an_error_never_a_missing_file() {
        let t = home();
        fs::create_dir_all(agentspace_dir(t.path())).unwrap();
        // A file with no records is valid (D128).
        fs::write(hosts_path(t.path()), b"{\"version\":0,\"hosts\":[]}").unwrap();
        assert_eq!(read(t.path()).unwrap(), Hosts::default());
        fs::write(
            hosts_path(t.path()),
            b"{\"version\":0,\"hosts\":[{\"project\":\"agentspace\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\"}]}",
        )
        .unwrap();
        assert_eq!(
            read(t.path()),
            Err(HostsError::NotValid(Invalid::StackOfAnotherProject))
        );
        fs::write(hosts_path(t.path()), b"\xFF").unwrap();
        assert_eq!(read(t.path()), Err(HostsError::NotValid(Invalid::NotUtf8)));
    }

    #[test]
    fn a_byte_order_mark_and_whitespace_are_read() {
        let t = home();
        fs::create_dir_all(agentspace_dir(t.path())).unwrap();
        fs::write(
            hosts_path(t.path()),
            b"\xEF\xBB\xBF{\n  \"version\": 0,\n  \"hosts\": [ {\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\"} ]\n}\r\n",
        )
        .unwrap();
        assert_eq!(read(t.path()).unwrap(), one());
    }

    #[test]
    fn a_folder_at_the_registry_is_not_valid_and_is_neither_read_as_missing_nor_replaced() {
        let t = home();
        fs::create_dir_all(hosts_path(t.path())).unwrap();
        assert_eq!(
            read(t.path()),
            Err(HostsError::Unreadable(Failure::NotAFile))
        );
        let held = lock(t.path()).unwrap();
        assert_eq!(
            write(t.path(), &added(), &held),
            Err(HostsError::Unwritable(Failure::NotAFile))
        );
        assert!(hosts_path(t.path()).is_dir());
        assert_eq!(
            leftovers(t.path()).len(),
            2,
            "hosts.json and hosts.lock alone"
        );
    }

    #[test]
    fn a_file_where_the_agentspace_folder_belongs_fails_each_call_and_writes_nothing() {
        let t = home();
        fs::write(agentspace_dir(t.path()), b"x").unwrap();
        assert_eq!(
            read(t.path()),
            Err(HostsError::Unreadable(Failure::FolderIsAFile))
        );
        assert_eq!(
            lock(t.path()).unwrap_err(),
            HostsError::CannotLock(Failure::FolderIsAFile)
        );
        assert_eq!(fs::read(agentspace_dir(t.path())).unwrap(), b"x");
    }

    #[test]
    fn the_lock_creates_its_folder_and_file_excludes_a_second_taker_and_lets_go_on_drop() {
        let t = home();
        let first = lock_waiting(t.path(), short()).unwrap();
        assert!(hosts_lock_path(t.path()).is_file());
        let began = Instant::now();
        assert_eq!(
            lock_waiting(t.path(), short()).unwrap_err(),
            HostsError::Busy
        );
        assert!(began.elapsed() >= Duration::from_millis(250));
        drop(first);
        lock_waiting(t.path(), short()).unwrap();
        assert!(
            hosts_lock_path(t.path()).is_file(),
            "The file is never deleted"
        );
    }

    #[test]
    fn a_lock_held_for_a_short_while_is_waited_for() {
        let t = home();
        let first = lock_waiting(t.path(), short()).unwrap();
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(first);
        });
        assert!(lock_waiting(t.path(), Duration::from_secs(5)).is_ok());
        releaser.join().unwrap();
    }

    #[test]
    fn a_folder_at_the_lock_fails_at_once_and_is_not_busy() {
        let t = home();
        fs::create_dir_all(hosts_lock_path(t.path())).unwrap();
        // Given the whole `LOCK_WAIT`, a failure that was wrongly waited for would take all of it,
        // so half of it tells the two apart however loaded the machine is (#0189: a 200 ms bound
        // under a 300 ms wait failed beside a parallel build).
        let began = Instant::now();
        assert_eq!(
            lock_waiting(t.path(), LOCK_WAIT).unwrap_err(),
            HostsError::CannotLock(Failure::CannotOpenLock)
        );
        assert!(began.elapsed() < LOCK_WAIT / 2);
    }

    #[test]
    fn a_reader_is_never_blocked_by_the_lock() {
        let t = home();
        let held = lock(t.path()).unwrap();
        write(t.path(), &added(), &held).unwrap();
        assert_eq!(read(t.path()).unwrap(), added());
    }

    #[test]
    fn a_file_that_exists_is_read_as_it_is() {
        let t = home();
        let held = lock(t.path()).unwrap();
        write(t.path(), &one(), &held).unwrap();
        // The record is read as written, with no type.
        assert_eq!(read(t.path()).unwrap(), one());
        let mut typed = added();
        typed.hosts[1].instance_type = Some("m9g.2xlarge".to_string());
        write(t.path(), &typed, &held).unwrap();
        assert_eq!(read(t.path()).unwrap(), typed);
    }

    // The setters (docs/state.md, "The instance type"; pins P11, P26, P30 and P31).

    fn registry_of(t: &tempfile::TempDir, hosts: &Hosts) {
        let held = lock(t.path()).unwrap();
        write(t.path(), hosts, &held).unwrap();
    }

    fn bytes_of(t: &tempfile::TempDir) -> Vec<u8> {
        fs::read(hosts_path(t.path())).unwrap()
    }

    #[test]
    fn no_setter_writes_a_file_from_a_missing_one() {
        // D128: with no file no project has a record, swimcoach's included, so every setter fails
        // with no record and makes no file.
        for project in ["swimcoach", "agentspace"] {
            let t = home();
            assert_eq!(
                set_instance_type(t.path(), project, None),
                Err(HostsError::Unwritable(Failure::NoSuchRecord))
            );
            assert_eq!(
                set_instance(t.path(), project, Some("i-0123456789abcdef0"), None),
                Err(HostsError::Unwritable(Failure::NoSuchRecord))
            );
            assert_eq!(
                set_last_success_at(t.path(), project, "2026-11-24T19:07:00Z"),
                Err(HostsError::Unwritable(Failure::NoSuchRecord))
            );
            assert_eq!(
                change_record(t.path(), &HostKey::linux_arm64(project), short(), |h| {
                    h.last_attempt_at = Some("2026-11-20T19:05:42Z".to_string());
                }),
                Err(HostsError::Unwritable(Failure::NoSuchRecord))
            );
            assert!(!hosts_path(t.path()).exists());
        }
    }

    #[test]
    fn a_project_with_no_record_fails_and_writes_nothing() {
        // With no file: no project has a record.
        let t = home();
        assert_eq!(
            set_instance_type(t.path(), "agentspace", Some("m9g.large")),
            Err(HostsError::Unwritable(Failure::NoSuchRecord))
        );
        assert_eq!(
            set_instance(t.path(), "agentspace", Some("i-0123456789abcdef0"), None),
            Err(HostsError::Unwritable(Failure::NoSuchRecord))
        );
        assert!(!hosts_path(t.path()).exists());
        // With a file: the bytes stay as they were.
        let t = home();
        registry_of(&t, &one());
        let before = bytes_of(&t);
        assert_eq!(
            set_instance_type(t.path(), "agentspace", None),
            Err(HostsError::Unwritable(Failure::NoSuchRecord))
        );
        assert_eq!(bytes_of(&t), before);
        assert!(
            Failure::NoSuchRecord
                .to_string()
                .starts_with("the registry has no record")
        );
    }

    #[test]
    fn a_project_not_in_its_normalized_form_is_refused_before_the_lock() {
        let t = home();
        for bad in ["", "Swim", "a b", "a\n", "../x"] {
            assert_eq!(
                set_instance_type(t.path(), bad, None),
                Err(HostsError::BadProject),
                "{bad:?}"
            );
        }
        assert!(!agentspace_dir(t.path()).exists());
    }

    #[test]
    fn setting_the_type_changes_that_record_alone_and_in_the_tables_order() {
        let t = home();
        let mut two = added();
        two.hosts[1].instance_id = Some("i-0fedcba9876543210".to_string());
        registry_of(&t, &two);
        set_instance_type(t.path(), "agentspace", Some("m9g.2xlarge")).unwrap();
        let mut expected = two.clone();
        expected.hosts[1].instance_type = Some("m9g.2xlarge".to_string());
        assert_eq!(read(t.path()).unwrap(), expected);
        let text = String::from_utf8(bytes_of(&t)).unwrap();
        assert!(text.contains(
            "\"instance_id\":\"i-0fedcba9876543210\",\"instance_type\":\"m9g.2xlarge\",\"last_attempt_at\":\"2026-11-20T19:05:42Z\"}"
        ));
        // The type removed again gives the file as it was.
        set_instance_type(t.path(), "agentspace", None).unwrap();
        assert_eq!(bytes_of(&t), serialize(&two).unwrap());
        // swimcoach's record, and its place, were never touched.
        assert_eq!(read(t.path()).unwrap().hosts[0], one().hosts[0]);
    }

    #[test]
    fn an_existing_file_that_does_not_change_is_not_rewritten() {
        let t = home();
        fs::create_dir_all(agentspace_dir(t.path())).unwrap();
        // Hand-formatted, which a rewrite would make compact.
        let spaced = b"{ \"version\": 0,\n  \"hosts\": [ {\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\"} ] }\n";
        fs::write(hosts_path(t.path()), spaced).unwrap();
        set_instance_type(t.path(), "swimcoach", None).unwrap();
        set_instance(t.path(), "swimcoach", None, None).unwrap();
        assert_eq!(bytes_of(&t), spaced);
        // A change is written, compactly.
        set_instance_type(t.path(), "swimcoach", Some("m9g.large")).unwrap();
        assert_ne!(bytes_of(&t), spaced);
    }

    #[test]
    fn the_id_and_the_type_are_removed_and_written_in_one_write_each() {
        let t = home();
        let mut full = added();
        full.hosts[0].instance_id = Some("i-0123456789abcdef0".to_string());
        full.hosts[0].instance_type = Some("m9g.xlarge".to_string());
        full.hosts[1].instance_id = Some("i-0fedcba9876543210".to_string());
        full.hosts[1].instance_type = Some("m9g.large".to_string());
        registry_of(&t, &full);
        // Step 2: both removed from one record.
        set_instance(t.path(), "agentspace", None, None).unwrap();
        let mut expected = full.clone();
        expected.hosts[1].instance_id = None;
        expected.hosts[1].instance_type = None;
        assert_eq!(read(t.path()).unwrap(), expected);
        // Step 4: both written.
        set_instance(
            t.path(),
            "agentspace",
            Some("i-0aaaaaaaaaaaaaaaa"),
            Some("m9g.2xlarge"),
        )
        .unwrap();
        expected.hosts[1].instance_id = Some("i-0aaaaaaaaaaaaaaaa".to_string());
        expected.hosts[1].instance_type = Some("m9g.2xlarge".to_string());
        assert_eq!(read(t.path()).unwrap(), expected);
        // A read-back with no type: the ID alone, the record left with none.
        set_instance(t.path(), "agentspace", Some("i-0bbbbbbbbbbbbbbbb"), None).unwrap();
        expected.hosts[1].instance_id = Some("i-0bbbbbbbbbbbbbbbb".to_string());
        expected.hosts[1].instance_type = None;
        assert_eq!(read(t.path()).unwrap(), expected);
        // swimcoach's record kept its own, throughout.
        assert_eq!(
            read(t.path()).unwrap().hosts[0].instance_type.as_deref(),
            Some("m9g.xlarge")
        );
    }

    #[test]
    fn a_value_that_is_not_of_its_form_is_refused_and_the_file_is_left_as_it_was() {
        let t = home();
        registry_of(&t, &added());
        let before = bytes_of(&t);
        let too_long = format!("m9g.{}", "a".repeat(61));
        for bad in [
            "M9G.XLARGE",
            "m9g",
            "m9g.xlarge\n",
            "m9g.xlarge ",
            "m9g.x.y",
            "",
            too_long.as_str(),
        ] {
            assert_eq!(
                set_instance_type(t.path(), "agentspace", Some(bad)),
                Err(HostsError::Unwritable(Failure::ChangeNotValid(
                    Invalid::Schema
                ))),
                "{bad:?}"
            );
            assert_eq!(bytes_of(&t), before, "{bad:?}");
        }
        assert_eq!(
            set_instance(t.path(), "agentspace", Some("i-0123"), Some("m9g.large")),
            Err(HostsError::Unwritable(Failure::ChangeNotValid(
                Invalid::Schema
            )))
        );
        assert_eq!(bytes_of(&t), before);
        // Sixty-four characters is the longest that is accepted.
        let longest = format!("m9g.{}", "a".repeat(60));
        assert_eq!(longest.len(), 64);
        set_instance_type(t.path(), "agentspace", Some(&longest)).unwrap();
    }

    #[test]
    fn a_file_that_is_not_valid_is_never_written_over_by_a_setter() {
        let t = home();
        fs::create_dir_all(agentspace_dir(t.path())).unwrap();
        let other_stack = b"{\"version\":0,\"hosts\":[{\"project\":\"agentspace\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\"}]}";
        fs::write(hosts_path(t.path()), other_stack).unwrap();
        assert_eq!(
            set_instance_type(t.path(), "agentspace", None),
            Err(HostsError::NotValid(Invalid::StackOfAnotherProject))
        );
        assert_eq!(bytes_of(&t), other_stack);
        let t = home();
        fs::create_dir_all(hosts_path(t.path())).unwrap();
        assert_eq!(
            set_instance_type(t.path(), "swimcoach", None),
            Err(HostsError::Unreadable(Failure::NotAFile))
        );
        assert!(hosts_path(t.path()).is_dir());
    }

    #[test]
    fn a_setter_holds_the_lock_while_it_works_and_waits_for_it_no_longer_than_it_is_given() {
        let t = home();
        let held = lock(t.path()).unwrap();
        let began = Instant::now();
        assert_eq!(
            change_record(t.path(), &HostKey::linux_arm64("swimcoach"), short(), |h| {
                h.instance_type = None
            }),
            Err(HostsError::Busy)
        );
        assert!(began.elapsed() >= Duration::from_millis(250));
        assert!(!hosts_path(t.path()).exists(), "Nothing was written");
        // The lock is released after the write, so the next taker gets it.
        drop(held);
        registry_of(&t, &one());
        set_instance_type(t.path(), "swimcoach", Some("m9g.large")).unwrap();
        assert!(try_lock(t.path()).unwrap().is_some());
        // The change reads the file under the lock: a change made while it waited is kept.
        let t = home();
        registry_of(&t, &one());
        let held = lock(t.path()).unwrap();
        let path = t.path().to_path_buf();
        let waiter = std::thread::spawn(move || {
            change_record(
                &path,
                &HostKey::linux_arm64("swimcoach"),
                Duration::from_secs(5),
                |h| {
                    h.instance_type = Some("m9g.large".to_string());
                },
            )
        });
        std::thread::sleep(Duration::from_millis(100));
        write(t.path(), &added(), &held).unwrap();
        drop(held);
        waiter.join().unwrap().unwrap();
        let after = read(t.path()).unwrap();
        assert_eq!(after.hosts.len(), 2, "The other writer's record is kept");
        assert_eq!(after.hosts[0].instance_type.as_deref(), Some("m9g.large"));
    }

    #[test]
    fn a_folder_at_the_lock_fails_a_setter_at_once_and_writes_nothing() {
        let t = home();
        fs::create_dir_all(hosts_lock_path(t.path())).unwrap();
        assert_eq!(
            set_instance_type(t.path(), "swimcoach", None),
            Err(HostsError::CannotLock(Failure::CannotOpenLock))
        );
        assert!(!hosts_path(t.path()).exists());
    }

    const WITH_RECORD: &[u8] = b"{\"version\":0,\"hosts\":[{\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\"},{\"project\":\"agentspace\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\",\"instance_id\":\"i-0fedcba9876543210\",\"instance_type\":\"m9g.large\",\"last_attempt_at\":\"2026-11-24T19:05:42Z\"}]}\n";

    #[test]
    fn the_last_success_is_set_on_one_record_after_the_attempt_and_nothing_else_changes() {
        let t = home();
        fs::create_dir_all(agentspace_dir(t.path())).unwrap();
        fs::write(hosts_path(t.path()), WITH_RECORD).unwrap();
        set_last_success_at(t.path(), "agentspace", "2026-11-24T19:07:00Z").unwrap();
        let after = String::from_utf8(bytes_of(&t)).unwrap();
        assert_eq!(
            after,
            String::from_utf8(WITH_RECORD.to_vec())
                .unwrap()
                .replace(
                    "\"last_attempt_at\":\"2026-11-24T19:05:42Z\"",
                    "\"last_attempt_at\":\"2026-11-24T19:05:42Z\",\"last_success_at\":\"2026-11-24T19:07:00Z\""
                )
        );
        assert_eq!(after.matches("last_success_at").count(), 1);
        let read_back = read(t.path()).unwrap();
        assert_eq!(read_back.hosts[0].last_success_at, None);
        assert_eq!(
            read_back.hosts[1].last_success_at.as_deref(),
            Some("2026-11-24T19:07:00Z")
        );
        // The lock is released after the write.
        assert!(try_lock(t.path()).unwrap().is_some());
        // A second call replaces the value.
        set_last_success_at(t.path(), "agentspace", "2026-11-24T19:09:00Z").unwrap();
        assert_eq!(
            read(t.path()).unwrap().hosts[1].last_success_at.as_deref(),
            Some("2026-11-24T19:09:00Z")
        );
    }

    #[test]
    fn the_other_setters_keep_a_last_success_exactly_as_they_read_it() {
        let t = home();
        fs::create_dir_all(agentspace_dir(t.path())).unwrap();
        fs::write(hosts_path(t.path()), WITH_RECORD).unwrap();
        set_last_success_at(t.path(), "agentspace", "2026-11-24T19:07:00Z").unwrap();
        set_instance_type(t.path(), "agentspace", None).unwrap();
        set_instance(t.path(), "agentspace", None, Some("m9g.xlarge")).unwrap();
        let h = read(t.path()).unwrap();
        assert_eq!(
            h.hosts[1].last_success_at.as_deref(),
            Some("2026-11-24T19:07:00Z")
        );
        assert_eq!(h.hosts[1].instance_type.as_deref(), Some("m9g.xlarge"));
    }

    #[test]
    fn the_last_success_of_a_project_with_no_record_or_a_bad_name_writes_nothing() {
        let t = home();
        fs::create_dir_all(agentspace_dir(t.path())).unwrap();
        fs::write(hosts_path(t.path()), WITH_RECORD).unwrap();
        assert_eq!(
            set_last_success_at(t.path(), "nobody", "2026-11-24T19:07:00Z"),
            Err(HostsError::Unwritable(Failure::NoSuchRecord))
        );
        for bad in ["", "Agentspace", "a/b", "agentspace\n"] {
            assert_eq!(
                set_last_success_at(t.path(), bad, "2026-11-24T19:07:00Z"),
                Err(HostsError::BadProject),
                "{bad:?}"
            );
        }
        assert_eq!(bytes_of(&t), WITH_RECORD);
        // With no file, a project with no record writes no file.
        let t = home();
        assert_eq!(
            set_last_success_at(t.path(), "nobody", "2026-11-24T19:07:00Z"),
            Err(HostsError::Unwritable(Failure::NoSuchRecord))
        );
        assert!(!hosts_path(t.path()).exists());
    }

    #[test]
    fn a_last_success_that_is_not_a_time_is_refused_and_nothing_is_written() {
        let t = home();
        fs::create_dir_all(agentspace_dir(t.path())).unwrap();
        fs::write(hosts_path(t.path()), WITH_RECORD).unwrap();
        for (bad, why) in [
            ("2026-11-24T19:07:00+00:00", Invalid::Schema),
            ("2026-11-24T19:07:00Z\n", Invalid::Schema),
            ("", Invalid::Schema),
            ("2026-11-24T19:07:60Z", Invalid::Schema),
            ("2026-02-30T00:00:00Z", Invalid::TimeNamesNoInstant),
        ] {
            assert_eq!(
                set_last_success_at(t.path(), "agentspace", bad),
                Err(HostsError::Unwritable(Failure::ChangeNotValid(why))),
                "{bad:?}"
            );
            assert_eq!(bytes_of(&t), WITH_RECORD, "{bad:?}");
        }
        let mut names = leftovers(t.path());
        names.sort();
        assert_eq!(
            names,
            ["hosts.json", "hosts.lock"],
            "No temporary file is left"
        );
    }

    // The keyed setters (docs/state.md, "A host's platform and names"; D91, pin P16).

    const TWO_PLATFORMS: &[u8] = b"{\"version\":0,\"hosts\":[{\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\"},{\"project\":\"agentspace\",\"platform\":\"linux/arm64\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\"},{\"project\":\"agentspace\",\"platform\":\"windows/amd64\",\"stack\":\"agentspace-windows-amd64-host-agentspace\",\"state\":\"ready\"}]}\n";

    #[test]
    fn a_keyed_setter_changes_its_platforms_record_alone_and_keeps_every_platform_as_read() {
        let t = home();
        fs::create_dir_all(agentspace_dir(t.path())).unwrap();
        fs::write(hosts_path(t.path()), TWO_PLATFORMS).unwrap();
        let win = HostKey::new("agentspace", "windows/amd64");
        set_instance_keyed(
            t.path(),
            &win,
            Some("i-0123456789abcdef0"),
            Some("m8a.4xlarge"),
        )
        .unwrap();
        let after = String::from_utf8(bytes_of(&t)).unwrap();
        assert_eq!(
            after,
            String::from_utf8(TWO_PLATFORMS.to_vec()).unwrap().replace(
                "\"stack\":\"agentspace-windows-amd64-host-agentspace\",\"state\":\"ready\"}",
                "\"stack\":\"agentspace-windows-amd64-host-agentspace\",\"state\":\"ready\",\"instance_id\":\"i-0123456789abcdef0\",\"instance_type\":\"m8a.4xlarge\"}"
            )
        );
        // The project-only setter means linux/arm64, and the written `linux/arm64` stays written.
        set_last_success_at(t.path(), "agentspace", "2026-11-26T19:07:00Z").unwrap();
        let h = read(t.path()).unwrap();
        assert_eq!(h.hosts[1].platform.as_deref(), Some("linux/arm64"));
        assert_eq!(
            h.hosts[1].last_success_at.as_deref(),
            Some("2026-11-26T19:07:00Z")
        );
        assert_eq!(h.hosts[2].last_success_at, None);
        assert_eq!(h.hosts[2].platform.as_deref(), Some("windows/amd64"));
        set_instance_type_keyed(t.path(), &win, None).unwrap();
        set_last_success_at_keyed(t.path(), &win, "2026-11-26T19:09:00Z").unwrap();
        let h = read(t.path()).unwrap();
        assert_eq!(h.hosts[2].instance_type, None);
        assert_eq!(
            h.hosts[2].last_success_at.as_deref(),
            Some("2026-11-26T19:09:00Z")
        );
    }

    #[test]
    fn a_keyed_setter_for_a_platform_with_no_record_or_a_bad_key_writes_nothing() {
        let t = home();
        registry_of(&t, &added());
        let before = bytes_of(&t);
        let amd = HostKey::new("agentspace", "linux/amd64");
        assert_eq!(
            set_instance_type_keyed(t.path(), &amd, None),
            Err(HostsError::Unwritable(Failure::NoSuchRecord))
        );
        // swimcoach's record is its linux/arm64 host alone.
        assert_eq!(
            set_instance_type_keyed(t.path(), &HostKey::new("swimcoach", "windows/amd64"), None),
            Err(HostsError::Unwritable(Failure::NoSuchRecord))
        );
        for bad in ["linux/amd64/v3", "", "../x", "Linux/amd64"] {
            assert_eq!(
                set_last_success_at_keyed(
                    t.path(),
                    &HostKey::new("agentspace", bad),
                    "2026-11-26T19:07:00Z"
                ),
                Err(HostsError::BadProject),
                "{bad:?}"
            );
        }
        assert_eq!(bytes_of(&t), before);
        // With no file, a key with no record writes no file.
        let t = home();
        assert_eq!(
            set_instance_keyed(t.path(), &amd, None, None),
            Err(HostsError::Unwritable(Failure::NoSuchRecord))
        );
        assert!(!hosts_path(t.path()).exists());
    }

    #[test]
    fn no_change_can_alter_a_records_platform() {
        let t = home();
        fs::create_dir_all(agentspace_dir(t.path())).unwrap();
        fs::write(hosts_path(t.path()), TWO_PLATFORMS).unwrap();
        let arm = HostKey::linux_arm64("agentspace");
        change_record(t.path(), &arm, short(), |h| {
            h.platform = None;
            h.instance_type = Some("m9g.large".to_string());
        })
        .unwrap();
        let h = read(t.path()).unwrap();
        assert_eq!(h.hosts[1].platform.as_deref(), Some("linux/arm64"));
        assert_eq!(h.hosts[1].instance_type.as_deref(), Some("m9g.large"));
    }
}
