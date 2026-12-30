//! A lease's folder whose files another program has open, on Windows (docs/state.md, "Release, and what it
//! leaves"; #0681): the delete waits for them, 10 seconds at the most over the whole folder.
//!
//! Every path is in a throwaway home, and no key is a real one. RFC 2119 keywords, and the capitals are
//! load-bearing.

#![cfg(windows)]

use std::fs::{self, File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use agentspace_credential::remove_lease_folder;

const ID: &str = "3f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";
const FILES: [&str; 3] = ["id_ed25519", "id_ed25519-cert.pub", "id_ed25519.pub"];

fn lease_folder(home: &Path) -> PathBuf {
    let folder = home.join(".agentspace").join("leases").join(ID);
    fs::create_dir_all(&folder).unwrap();
    for name in FILES {
        fs::write(folder.join(name), "no key").unwrap();
    }
    folder
}

/// Opens the file as OpenSSH does: shared for reading and writing, and not for deleting.
fn hold(path: &Path) -> File {
    OpenOptions::new()
        .read(true)
        .share_mode(0x1 | 0x2)
        .open(path)
        .unwrap()
}

// Plant: hd1-one-try.
#[test]
fn a_key_that_is_open_for_a_moment_goes_with_its_folder() {
    let home = tempfile::tempdir().unwrap();
    let folder = lease_folder(home.path());
    let held = hold(&folder.join(FILES[0]));
    std::thread::scope(|scope| {
        let _ = scope.spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            drop(held);
        });
        remove_lease_folder(home.path(), ID).unwrap();
    });
    assert!(!folder.exists());
}

#[test]
fn files_that_stay_open_are_named_with_the_systems_number_after_ten_seconds_in_all() {
    let home = tempfile::tempdir().unwrap();
    let folder = lease_folder(home.path());
    let held = [hold(&folder.join(FILES[0])), hold(&folder.join(FILES[1]))];
    let began = Instant::now();
    // On a thread of its own, since the time is counted for each.
    let refused = std::thread::scope(|scope| {
        scope
            .spawn(|| remove_lease_folder(home.path(), ID))
            .join()
            .unwrap()
    })
    .unwrap_err();
    let took = began.elapsed();
    drop(held);
    let named = |name: &str| format!("~/.agentspace/leases/{ID}/{name}");
    let mut left = refused.leftovers.clone();
    left.sort();
    assert_eq!(left, [named(FILES[0]), named(FILES[1])]);
    assert!(
        refused
            .message
            .ends_with(" are still there: Windows error 32"),
        "The message ends in the number"
    );
    assert!(
        took >= Duration::from_secs(10) && took < Duration::from_secs(30),
        "{took:?}"
    );
    // The next release finishes it.
    remove_lease_folder(home.path(), ID).unwrap();
    assert!(!folder.exists());
}
