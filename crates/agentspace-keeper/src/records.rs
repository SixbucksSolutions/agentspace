//! The holder records' files, over `agentspace-keeper-files` and `agentspace-state` (docs/state.md,
//! The holder record; Another host's holder; Replacing a file).

use crate::{RecordRead, Records};
use agentspace_hosts::HostKey;
use agentspace_keeper_api::HolderRecord;
use agentspace_keeper_files::{
    holder_record_file_keyed, parse_holder_record_keyed, serialize_holder_record_keyed,
};
use agentspace_state::write_atomically;
use std::io::ErrorKind;
use std::path::Path;

/// The real [`Records`]: `<state folder>\board-holder.<host name>.json` for each host (state.md,
/// Another host's holder; pin P12; D128).
///
/// - **A read tells three answers apart besides a valid record** (keeper.md, Trusting the record,
///   item 1; state.md, The holder record; D134, R1): a file that is not found is
///   [`RecordRead::Missing`]; a file read whole that cannot be parsed, whose members do not have
///   their forms, or whose platform or hostname differs from the file's after applying defaults
///   (D259 H5) is [`RecordRead::NotValid`]; and a file that
///   could not be read, by any other I/O error, such as a sharing violation, is
///   [`RecordRead::Unreadable`]. The bytes are read by the tolerant reader of state.md, so a
///   record written before v0.12 is read as a `linux/arm64` host's.
/// - **A write is strict to the schema, and atomic**: the bytes are
///   `serialize_holder_record_keyed`'s, with `platform` only for a host that is not `linux/arm64`,
///   and `host` only for a nondefault host. They replace the file with `write_atomically`, so a reader never sees half a record. A
///   record the schema refuses is not written.
/// - **A removal of a record that is already gone is `Ok`.**
///
/// It writes to no stream and never panics on bad input.
#[derive(Debug, Default, Clone, Copy)]
pub struct FileRecords {
    _private: (),
}

impl FileRecords {
    pub fn new() -> FileRecords {
        FileRecords { _private: () }
    }
}

/// Every method is the trait's default, the host's real file.
impl Records for FileRecords {}

/// A host's record file, read tolerantly, for the platform and hostname in its key, giving
/// one of the answers of [`RecordRead`] (D134, R1).
pub(crate) fn read_file(state_dir: &Path, host: &HostKey) -> RecordRead {
    match agentspace_state::read_state(&state_dir.join(holder_record_file_keyed(host))) {
        Ok(bytes) => match parse_holder_record_keyed(&bytes, host) {
            Some(record) => RecordRead::Valid(record),
            None => RecordRead::NotValid,
        },
        Err(e) if e.kind() == ErrorKind::NotFound => RecordRead::Missing,
        // The number alone, never the system's localized text, as the lock's and the state
        // folder's errors are written (D138, K2).
        Err(e) => RecordRead::Unreadable(match e.raw_os_error() {
            Some(n) => format!("Windows error {n}."),
            None => e.to_string(),
        }),
    }
}

/// Writes a host's record file atomically, strict to the schema.
pub(crate) fn write_file(
    state_dir: &Path,
    host: &HostKey,
    record: &HolderRecord,
) -> Result<(), String> {
    let bytes = serialize_holder_record_keyed(record, host).map_err(|e| e.0)?;
    write_atomically(&state_dir.join(holder_record_file_keyed(host)), &bytes)
        .map_err(|e| e.to_string())
}

/// Removes a host's record file; one already gone is `Ok`.
pub(crate) fn remove_file(state_dir: &Path, host: &HostKey) -> Result<(), String> {
    match std::fs::remove_file(state_dir.join(holder_record_file_keyed(host))) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How long the held-open test keeps the record open, in milliseconds: well inside the
    /// replace's 5-second wait (state.md, Replacing a file), which MUST exceed it.
    #[cfg(windows)]
    const HOLD_MS: u64 = 150;

    fn record() -> HolderRecord {
        HolderRecord {
            port: None,
            pid: 4242,
            process_started_at: "2026-11-19T04:05:06.123Z".to_string(),
            lease_id: "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d".to_string(),
            alias: "agentspace-demo-0a1b2c3d".to_string(),
        }
    }

    fn state() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("agentspace-keeper-unit-records-")
            .tempdir()
            .expect("A throwaway folder can be made")
    }

    /// swimcoach's `linux/arm64` host, an ordinary host (D128).
    fn swim() -> HostKey {
        HostKey::linux_arm64("swimcoach")
    }

    fn file(dir: &tempfile::TempDir) -> std::path::PathBuf {
        dir.path().join("board-holder.swimcoach.json")
    }

    fn valid(r: HolderRecord) -> RecordRead {
        RecordRead::Valid(r)
    }

    /// #0691: with a writer's new temporary file beside it, a record that is not found is not missing.
    #[test]
    fn a_record_that_is_being_replaced_is_never_missing() {
        let dir = state();
        let temporary = "board-holder.swimcoach.json.0123456789abcdef0123456789abcdef.tmp";
        std::fs::write(dir.path().join(temporary), b"x").unwrap();
        let read = FileRecords::new().read_host(dir.path(), &swim());
        assert!(matches!(read, RecordRead::Unreadable(_)), "{read:?}");
    }

    /// D134, R1: a file that is not found, in a state folder that is there or not, is missing.
    // Plant: r1-missing-as-not-valid
    #[test]
    fn a_missing_record_is_missing() {
        let dir = state();
        assert_eq!(
            (
                FileRecords::new().read_host(dir.path(), &swim()),
                FileRecords::new().read_host(&dir.path().join("none"), &swim()),
            ),
            (RecordRead::Missing, RecordRead::Missing)
        );
    }

    #[test]
    fn a_record_written_is_read_back_and_is_the_files_bytes() {
        let dir = state();
        let records = FileRecords::new();
        records
            .write_host(dir.path(), &swim(), &record())
            .expect("It is written");
        assert_eq!(records.read_host(dir.path(), &swim()), valid(record()));
        assert_eq!(
            std::fs::read_to_string(file(&dir)).expect("The file is UTF-8"),
            "{\"pid\":4242,\"process_started_at\":\"2026-11-19T04:05:06.123Z\",\
             \"lease_id\":\"0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d\",\
             \"alias\":\"agentspace-demo-0a1b2c3d\"}\n"
        );
    }

    #[test]
    fn a_write_replaces_the_record_and_leaves_no_other_file() {
        let dir = state();
        let records = FileRecords::new();
        records.write_host(dir.path(), &swim(), &record()).unwrap();
        let mut second = record();
        second.pid = 77;
        records.write_host(dir.path(), &swim(), &second).unwrap();
        assert_eq!(records.read_host(dir.path(), &swim()), valid(second));
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(
            names,
            vec![std::ffi::OsString::from("board-holder.swimcoach.json")]
        );
    }

    /// A keeper-level guard of the replace's wait (state.md, Replacing a file): a reader that holds
    /// the record open without sharing delete makes the replace meet a sharing violation until it
    /// lets go, and the keeper's write waits that out rather than failing.
    #[cfg(windows)]
    #[test]
    fn a_record_write_waits_out_a_reader_holding_it_open_without_sharing_delete() {
        use std::os::windows::fs::OpenOptionsExt;
        use std::sync::{Arc, Barrier};
        const FILE_SHARE_READ: u32 = 1;
        let dir = state();
        let records = FileRecords::new();
        records.write_host(dir.path(), &swim(), &record()).unwrap();
        // Open for reading, sharing read only: a replace of the file fails while this is open.
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(file(&dir))
            .expect("The record can be held open");
        let ready = Arc::new(Barrier::new(2));
        let release = {
            let ready = Arc::clone(&ready);
            std::thread::spawn(move || {
                ready.wait();
                std::thread::sleep(std::time::Duration::from_millis(HOLD_MS));
                drop(held);
            })
        };
        let mut second = record();
        second.pid = 77;
        // The handle is open before this point, and the hold is timed from just before the write.
        ready.wait();
        let written = records.write_host(dir.path(), &swim(), &second);
        release.join().expect("The releasing thread finishes");
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(
            (written, records.read_host(dir.path(), &swim()), names),
            (
                Ok(()),
                valid(second),
                vec![std::ffi::OsString::from("board-holder.swimcoach.json")]
            )
        );
    }

    /// D134, R1: a record read whole that fails item 1 is not valid: unparseable JSON, a member
    /// missing or of the wrong type or form, a bad alias, a PID out of range.
    // Plant: r1-not-valid-as-missing
    #[test]
    fn a_record_read_whole_that_is_not_in_its_form_is_not_valid() {
        let dir = state();
        for text in [
            "",
            "not json",
            "[]",
            "{\"pid\":0,\"process_started_at\":\"2026-11-19T04:05:06.123Z\",\"lease_id\":\"0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d\",\"alias\":\"agentspace-demo-0a1b2c3d\"}",
            "{\"pid\":2147483648,\"process_started_at\":\"2026-11-19T04:05:06.123Z\",\"lease_id\":\"0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d\",\"alias\":\"agentspace-demo-0a1b2c3d\"}",
            "{\"process_started_at\":\"2026-11-19T04:05:06.123Z\",\"lease_id\":\"0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d\",\"alias\":\"agentspace-demo-0a1b2c3d\"}",
            "{\"pid\":\"7\",\"process_started_at\":\"2026-11-19T04:05:06.123Z\",\"lease_id\":\"0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d\",\"alias\":\"agentspace-demo-0a1b2c3d\"}",
            "{\"pid\":7,\"process_started_at\":\"2026-11-19T04:05:06Z\",\"lease_id\":\"0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d\",\"alias\":\"agentspace-demo-0a1b2c3d\"}",
            "{\"pid\":7,\"process_started_at\":\"2026-11-19T04:05:06.123Z\",\"lease_id\":\"x\",\"alias\":\"agentspace-demo-0a1b2c3d\"}",
            "{\"pid\":7,\"process_started_at\":\"2026-11-19T04:05:06.123Z\",\"lease_id\":\"0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d\",\"alias\":\"-bad\"}",
        ] {
            std::fs::write(file(&dir), text).unwrap();
            assert_eq!(
                FileRecords::new().read_host(dir.path(), &swim()),
                RecordRead::NotValid,
                "For {text:?}"
            );
        }
    }

    /// D134, R1: a path that cannot be read, by an error other than not found, is unreadable,
    /// never missing or not valid. A folder where the file belongs cannot be read as a file.
    // Plant: r1-io-error-as-not-valid
    #[test]
    fn a_record_that_cannot_be_read_is_unreadable() {
        let dir = state();
        std::fs::create_dir(file(&dir)).unwrap();
        let read = FileRecords::new().read_host(dir.path(), &swim());
        assert!(
            matches!(&read, RecordRead::Unreadable(e) if !e.is_empty()),
            "{read:?}"
        );
    }

    /// D134, R1 and R3: a valid record held open by another process without sharing read, as a
    /// writer or a scanner may hold it for a moment, meets a sharing violation, and is unreadable,
    /// never not valid; once it is let go, it reads as valid again.
    // Plant: r1-io-error-as-not-valid
    #[cfg(windows)]
    #[test]
    fn a_valid_record_held_open_without_sharing_read_is_unreadable() {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_DELETE: u32 = 4;
        let dir = state();
        let records = FileRecords::new();
        records.write_host(dir.path(), &swim(), &record()).unwrap();
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_DELETE)
            .open(file(&dir))
            .expect("The record can be held open");
        let during = records.read_host(dir.path(), &swim());
        drop(held);
        let after = records.read_host(dir.path(), &swim());
        assert!(
            matches!(&during, RecordRead::Unreadable(e) if !e.is_empty())
                && after == valid(record()),
            "During: {during:?}; after: {after:?}"
        );
    }

    #[test]
    fn a_record_the_schema_refuses_is_not_written() {
        let dir = state();
        let mut bad = record();
        bad.alias = "plain".to_string();
        let error = FileRecords::new()
            .write_host(dir.path(), &swim(), &bad)
            .expect_err("The schema refuses it");
        assert!(!error.is_empty());
        assert!(!file(&dir).exists());
    }

    #[test]
    fn a_write_into_a_missing_folder_is_an_error_and_makes_no_folder() {
        let dir = state();
        let missing = dir.path().join("none");
        let error = FileRecords::new()
            .write_host(&missing, &swim(), &record())
            .expect_err("The folder is missing");
        assert!(!error.is_empty());
        assert!(!missing.exists());
    }

    #[test]
    fn a_removal_removes_the_record_and_one_already_gone_is_ok() {
        let dir = state();
        let records = FileRecords::new();
        records.write_host(dir.path(), &swim(), &record()).unwrap();
        assert_eq!(records.remove_host(dir.path(), &swim()), Ok(()));
        assert!(!file(&dir).exists());
        assert_eq!(records.remove_host(dir.path(), &swim()), Ok(()));
        // A missing state folder holds no record either.
        assert_eq!(
            records.remove_host(&dir.path().join("none"), &swim()),
            Ok(())
        );
    }

    #[test]
    fn a_record_that_cannot_be_removed_is_an_error() {
        // A folder where the file belongs cannot be removed as a file.
        let dir = state();
        std::fs::create_dir(file(&dir)).unwrap();
        let error = FileRecords::new()
            .remove_host(dir.path(), &swim())
            .expect_err("A folder is not a record");
        assert!(!error.is_empty());
        assert!(file(&dir).is_dir());
    }

    #[test]
    fn another_hosts_record_is_its_own_file_and_leaves_swimcoachs_alone() {
        let dir = state();
        let records = FileRecords::new();
        let demo = HostKey::linux_arm64("demo");
        records
            .write_host(dir.path(), &demo, &record())
            .expect("It is written");
        assert!(dir.path().join("board-holder.demo.json").is_file());
        assert!(!file(&dir).exists());
        assert_eq!(records.read_host(dir.path(), &demo), valid(record()));
        assert_eq!(records.read_host(dir.path(), &swim()), RecordRead::Missing);
        assert_eq!(records.remove_host(dir.path(), &demo), Ok(()));
        assert!(!dir.path().join("board-holder.demo.json").exists());
        assert_eq!(records.remove_host(dir.path(), &demo), Ok(()));
    }

    /// keeper.md, A host's key and name: two hosts of one project have two records, and a host of
    /// another platform's record names its platform; a `linux/arm64` record stays v0.11's bytes
    /// (pins P12, P14 and P16).
    #[test]
    fn two_hosts_of_one_project_have_two_records_and_only_off_linux_arm64_one_names_its_platform() {
        let dir = state();
        let records = FileRecords::new();
        let arm = HostKey::linux_arm64("demo");
        let win = HostKey::new("demo", "windows/amd64");
        let mut other = record();
        other.pid = 77;
        records.write_host(dir.path(), &arm, &record()).unwrap();
        records.write_host(dir.path(), &win, &other).unwrap();
        let arm_file = dir.path().join("board-holder.demo.json");
        let win_file = dir.path().join("board-holder.demo.windows-amd64.json");
        assert!(
            !std::fs::read_to_string(&arm_file)
                .unwrap()
                .contains("platform")
        );
        assert!(
            std::fs::read_to_string(&win_file)
                .unwrap()
                .ends_with(",\"platform\":\"windows/amd64\"}\n")
        );
        assert_eq!(records.read_host(dir.path(), &arm), valid(record()));
        assert_eq!(records.read_host(dir.path(), &win), valid(other.clone()));
        records.remove_host(dir.path(), &win).unwrap();
        assert!(!win_file.exists());
        assert_eq!(records.read_host(dir.path(), &arm), valid(record()));
        // swimcoach on another platform is another host.
        let swim_win = HostKey::new("swimcoach", "windows/amd64");
        records.write_host(dir.path(), &swim_win, &other).unwrap();
        assert!(
            dir.path()
                .join("board-holder.swimcoach.windows-amd64.json")
                .is_file()
        );
        assert_eq!(records.read_host(dir.path(), &swim()), RecordRead::Missing);
    }

    /// keeper.md, Trusting the record, item 1: a record whose platform is not its file's host's is
    /// not valid (D134, R1), and a record written before v0.12, with no `platform`, is
    /// `linux/arm64`'s (pin P16).
    #[test]
    fn a_record_whose_platform_is_not_its_files_is_not_valid_and_an_old_one_is_linux_arm64s() {
        let dir = state();
        let records = FileRecords::new();
        let win = HostKey::new("demo", "windows/amd64");
        let old = "{\"pid\":4242,\"process_started_at\":\"2026-11-19T04:05:06.123Z\",\"lease_id\":\"0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d\",\"alias\":\"agentspace-demo-0a1b2c3d\"}\n";
        std::fs::write(dir.path().join("board-holder.demo.json"), old).unwrap();
        std::fs::write(file(&dir), old).unwrap();
        std::fs::write(dir.path().join("board-holder.demo.windows-amd64.json"), old).unwrap();
        assert_eq!(
            records.read_host(dir.path(), &HostKey::linux_arm64("demo")),
            valid(record())
        );
        assert_eq!(records.read_host(dir.path(), &swim()), valid(record()));
        assert_eq!(records.read_host(dir.path(), &win), RecordRead::NotValid);
        let amd = old.replace("}\n", ",\"platform\":\"linux/amd64\"}\n");
        std::fs::write(
            dir.path().join("board-holder.demo.windows-amd64.json"),
            &amd,
        )
        .unwrap();
        assert_eq!(records.read_host(dir.path(), &win), RecordRead::NotValid);
        let explicit = old.replace("}\n", ",\"platform\":\"linux/arm64\"}\n");
        std::fs::write(dir.path().join("board-holder.demo.json"), &explicit).unwrap();
        assert_eq!(
            records.read_host(dir.path(), &HostKey::linux_arm64("demo")),
            valid(record())
        );
    }
}
