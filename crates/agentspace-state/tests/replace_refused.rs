//! What waiting does not change fails a replace at once (docs/state.md, Replacing a file): a
//! read-only file, a folder in the file's place, and a missing folder. A link there is no refusal.
//!
//! Each write is given a wait of 60 seconds and has to be back in far less, so a slow machine does
//! not fail a test and a write that waited cannot pass one.
//!
//! Windows only. Only throwaway folders under the temp folder are touched.
#![cfg(windows)]

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use agentspace_state::{WriteFailure, write_atomically_within};

fn sandbox() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("agentspace-replace-refused-")
        .tempdir()
        .expect("A throwaway folder")
}

/// How the write failed, with the folder's names after it.
#[track_caller]
fn refused_at_once(path: &Path) -> (WriteFailure, Vec<String>) {
    let began = Instant::now();
    let failure = write_atomically_within(path, b"new", Duration::from_secs(60)).unwrap_err();
    let took = began.elapsed();
    assert!(took < Duration::from_secs(20), "It waited: {took:?}");
    let mut names: Vec<String> = fs::read_dir(path.parent().unwrap())
        .map(|entries| {
            entries
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    (failure, names)
}

#[test]
#[expect(
    clippy::permissions_set_readonly_false,
    reason = "Only on Unix would it open the throwaway file to everybody, and for a moment"
)]
fn a_read_only_file_is_refused_at_once_with_windows_error_5() {
    let t = sandbox();
    let p = t.path().join("hosts.json");
    fs::write(&p, b"old").unwrap();
    let mut rules = fs::metadata(&p).unwrap().permissions();
    rules.set_readonly(true);
    fs::set_permissions(&p, rules.clone()).unwrap();
    let got = refused_at_once(&p);
    rules.set_readonly(false);
    fs::set_permissions(&p, rules).unwrap();
    assert_eq!(
        got,
        (
            WriteFailure::CannotReplace(5),
            vec!["hosts.json".to_string()]
        )
    );
    assert_eq!(fs::read(&p).unwrap(), b"old");
}

#[test]
fn a_folder_in_the_files_place_is_refused_at_once() {
    let t = sandbox();
    let p = t.path().join("hosts.json");
    fs::create_dir(&p).unwrap();
    assert_eq!(
        refused_at_once(&p),
        (
            WriteFailure::FolderInItsPlace,
            vec!["hosts.json".to_string()]
        )
    );
    assert!(p.is_dir());
}

/// A link in the file's place is itself what the rename replaces, as it was before the replace opened
/// the file first (#0636): the write goes through, and the folder the junction leads to, with the
/// file in it, is not touched.
#[test]
fn a_junction_in_the_files_place_is_replaced_and_what_it_leads_to_is_not_touched() {
    let t = sandbox();
    let real = t.path().join("real");
    fs::create_dir(&real).unwrap();
    fs::write(real.join("inside"), b"kept").unwrap();
    let p = t.path().join("hosts.json");
    let made = std::process::Command::new("cmd")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(&p)
        .arg(&real)
        .output()
        .unwrap();
    assert!(made.status.success(), "The junction is made");
    assert_eq!(
        write_atomically_within(&p, b"new", Duration::from_secs(60)),
        Ok(())
    );
    assert!(fs::symlink_metadata(&p).unwrap().is_file());
    assert_eq!(fs::read(&p).unwrap(), b"new");
    assert_eq!(fs::read(real.join("inside")).unwrap(), b"kept");
}

#[test]
fn a_missing_folder_is_refused_at_once_with_windows_error_3() {
    let t = sandbox();
    let folder = t.path().join("nope");
    assert_eq!(
        refused_at_once(&folder.join("hosts.json")),
        (WriteFailure::CannotMakeTemporary(Some(3)), Vec::new())
    );
    assert!(!folder.exists());
}
