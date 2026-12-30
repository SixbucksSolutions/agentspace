//! The Tailscale client's file that could not be written or deleted says which step failed and the
//! system's own number (#0683; D252 A12). In each test the system itself refuses, and the number is the
//! one that a direct call gets from the same refusal. A client is stored on Windows alone, and removed on
//! every system. Every file is in a throwaway folder, and the secret is made up.

mod unwritten_support;

use std::fs;
use std::path::{Path, PathBuf};

use agentspace_state::{TailscaleFailure, remove_tailscale_client};
use unwritten_support::*;

fn expected(why: &str) -> String {
    format!("The Tailscale client's file could not be written: {why}.")
}

fn path_of(home: &Path) -> PathBuf {
    home.join(".agentspace").join("tailscale-client.json")
}

/// The whole message of a removal that the system refused.
fn refused(removed: Result<bool, TailscaleFailure>) -> String {
    removed.expect_err("The removal was refused").to_string()
}

#[test]
fn a_folder_in_the_files_place_cannot_be_deleted_and_the_number_is_named() {
    let home = tempfile::tempdir().unwrap();
    let path = path_of(home.path());
    fs::create_dir_all(&path).unwrap();
    let other = home.path().join("other");
    fs::create_dir(&other).unwrap();
    let n = number_of(fs::remove_file(&other));
    assert_eq!(
        refused(remove_tailscale_client(home.path())),
        expected(&format!("the file could not be deleted: {n}"))
    );
    assert!(path.is_dir());
}

#[cfg(unix)]
#[test]
fn a_folder_that_keeps_its_files_names_the_deletion_and_the_number() {
    let home = tempfile::tempdir().unwrap();
    let path = path_of(home.path());
    let folder = path.parent().unwrap();
    fs::create_dir_all(folder).unwrap();
    fs::write(&path, b"x").unwrap();
    fs::write(folder.join("probe"), b"x").unwrap();
    let _read_only = ReadOnlyFolder::new(folder);
    let direct = fs::remove_file(folder.join("probe"));
    if direct.is_ok() {
        println!("Skipped: the system refuses this user nothing, as root");
        return;
    }
    let n = number_of(direct);
    assert_eq!(
        refused(remove_tailscale_client(home.path())),
        expected(&format!("the file could not be deleted: {n}"))
    );
    assert!(path.is_file());
}

#[cfg(windows)]
mod stored {
    use super::*;
    use agentspace_state::store_tailscale_client;

    const SECRET: &str = "tskey-client-kS06MADEUP-secretS06xxxxxxxxxxxxxxxx";

    fn store(home: &Path) -> Result<(), TailscaleFailure> {
        store_tailscale_client(home, SECRET, 1_797_465_600)
    }

    fn refusal_of_a_store(home: &Path) -> String {
        store(home).expect_err("The store was refused").to_string()
    }

    #[test]
    fn a_file_in_the_folders_place_names_the_folder_and_the_number() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join(".agentspace");
        fs::write(&folder, b"not a folder").unwrap();
        let n = number_of(fs::create_dir(&folder));
        assert_eq!(
            refusal_of_a_store(home.path()),
            expected(&format!("the folder could not be made: {n}"))
        );
    }

    #[test]
    fn a_folder_with_a_deny_rule_names_the_temporary_file_and_the_number() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join(".agentspace");
        fs::create_dir(&folder).unwrap();
        let _deny = Deny::on(&folder, "WD");
        let n = number_of(fs::File::create_new(folder.join("probe")));
        assert_eq!(
            refusal_of_a_store(home.path()),
            expected(&format!("the temporary file could not be made: {n}"))
        );
    }

    #[test]
    fn a_file_that_another_holds_stays_in_use_and_names_the_number() {
        let home = tempfile::tempdir().unwrap();
        store(home.path()).unwrap();
        let path = path_of(home.path());
        let before = fs::read(&path).unwrap();
        let holder = hold_alone(&path);
        let n = number_of(fs::File::open(&path));
        assert_eq!(
            refusal_of_a_store(home.path()),
            expected(&format!("the file stayed in use: {n}"))
        );
        drop(holder);
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    #[test]
    fn a_read_only_file_cannot_be_replaced_and_the_number_is_named() {
        let home = tempfile::tempdir().unwrap();
        store(home.path()).unwrap();
        let path = path_of(home.path());
        let before = fs::read(&path).unwrap();
        let _read_only = ReadOnlyFile::new(&path);
        let n = number_of(fs::OpenOptions::new().write(true).open(&path));
        assert_eq!(
            refusal_of_a_store(home.path()),
            expected(&format!("the file could not be replaced: {n}"))
        );
        assert_eq!(fs::read(&path).unwrap(), before);
    }
}
