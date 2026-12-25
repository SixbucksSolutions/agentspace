//! A host's `run-refused` note: its last provisioning run ended because AWS refused a command that
//! sets the host up (docs/state.md, A host's folder; D195 R4).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **The note holds one fixed sentence and the time it was written, and MUST NOT hold AWS's words
//!   or an ID.** Why AWS refused is in the run's `provision.log`.
//! - **Only a provisioning run writes or removes it, under its host's `provision.lock`**: the run
//!   that ends on a refusal writes it, and the next run removes it as it begins. `retire` removes it
//!   with the rest of the folder.
//! - **It is written straight to its path, not through a temporary file.** A reader that meets half
//!   of it finds no note it can read, and reads again at its next poll.

use std::io;
use std::path::Path;

use agentspace_state::{format_time, parse_time};

use crate::key::HostKey;
use crate::paths::host_run_refused_path_keyed;

/// What follows the time and a space on the note's one line.
const SENTENCE: &str = "AWS refused a command that sets this host up.\n";

/// Writes the host `key`'s note, as of the Unix second `now`, over one that is there. The host's
/// folder is there already: the caller holds its `provision.lock`.
pub fn write_run_refused(home: &Path, key: &HostKey, now: i64) -> io::Result<()> {
    std::fs::write(
        host_run_refused_path_keyed(home, key),
        format!("{} {SENTENCE}", format_time(now)),
    )
}

/// Removes the host `key`'s note. One that is not there is no error.
pub fn remove_run_refused(home: &Path, key: &HostKey) -> io::Result<()> {
    match std::fs::remove_file(host_run_refused_path_keyed(home, key)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// The Unix second the host `key`'s note was written, or `None` when there is no note, or it cannot
/// be read or is not a whole note as [`write_run_refused`] writes it.
pub fn read_run_refused(home: &Path, key: &HostKey) -> Option<i64> {
    let text = std::fs::read_to_string(host_run_refused_path_keyed(home, key)).ok()?;
    parse_time(text.strip_suffix(SENTENCE)?.strip_suffix(' ')?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: i64 = 1_795_075_954;

    fn host() -> (tempfile::TempDir, HostKey, std::path::PathBuf) {
        let home = tempfile::tempdir().unwrap();
        let key = HostKey::new("orchard", "linux/amd64");
        let path = host_run_refused_path_keyed(home.path(), &key);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        (home, key, path)
    }

    #[test]
    fn a_note_is_one_line_with_its_time_and_is_read_back() {
        let (home, key, path) = host();
        assert_eq!(read_run_refused(home.path(), &key), None);
        write_run_refused(home.path(), &key, T0).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "2026-11-19T08:12:34Z AWS refused a command that sets this host up.\n"
        );
        assert_eq!(read_run_refused(home.path(), &key), Some(T0));
        // Written again, it holds the later time alone.
        write_run_refused(home.path(), &key, T0 + 60).unwrap();
        assert_eq!(read_run_refused(home.path(), &key), Some(T0 + 60));
        // Another platform's host has its own.
        let arm = HostKey::linux_arm64("orchard");
        assert_eq!(read_run_refused(home.path(), &arm), None);
    }

    #[test]
    fn a_note_is_removed_and_one_that_is_not_there_is_no_error() {
        let (home, key, path) = host();
        remove_run_refused(home.path(), &key).unwrap();
        write_run_refused(home.path(), &key, T0).unwrap();
        remove_run_refused(home.path(), &key).unwrap();
        assert!(!path.exists());
        // A folder in its place is neither removed nor written over.
        std::fs::create_dir(&path).unwrap();
        assert!(remove_run_refused(home.path(), &key).is_err());
        assert!(write_run_refused(home.path(), &key, T0).is_err());
        assert_eq!(read_run_refused(home.path(), &key), None);
    }

    #[test]
    fn anything_but_a_whole_note_is_none() {
        let (home, key, path) = host();
        for text in [
            "",
            "2026-11-19T08:12:34Z",
            "2026-11-19T08:12:34Z AWS refused a comm",
            "2026-11-19T08:12:34Z AWS refused a command that sets this host up.",
            "yesterday AWS refused a command that sets this host up.\n",
            " AWS refused a command that sets this host up.\n",
        ] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(read_run_refused(home.path(), &key), None, "{text:?}");
        }
        std::fs::write(&path, [0xff, 0xfe]).unwrap();
        assert_eq!(read_run_refused(home.path(), &key), None);
    }
}
