//! The regions file that could not be written says which step failed and the system's own number
//! (#0683; D252 A12). In each test the system itself refuses the write, and the number is the one that
//! a direct call gets from the same refusal. Every file is in a throwaway folder.

mod unwritten_support;

use std::fs;

use agentspace_state::{Regions, RegionsFailure, regions_path, write_regions};
use unwritten_support::*;

fn expected(why: &str) -> String {
    format!("The regions file could not be written: {why}.")
}

/// The whole message of a write that the system refused.
fn refused(written: Result<(), RegionsFailure>) -> String {
    written.expect_err("The write was refused").to_string()
}

/// Another content than the default, so that a write that went through would be seen.
fn other() -> Regions {
    Regions {
        current: "us-east-1".to_string(),
        ..Regions::default()
    }
}

#[test]
fn a_file_in_the_folders_place_names_the_folder_and_the_number() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join(".agentspace");
    fs::write(&folder, b"not a folder").unwrap();
    let n = number_of(fs::create_dir(&folder));
    assert_eq!(
        refused(write_regions(home.path(), &other())),
        expected(&format!("the folder could not be made: {n}"))
    );
}

#[test]
fn a_folder_in_the_files_place_is_said_and_has_no_number() {
    let home = tempfile::tempdir().unwrap();
    fs::create_dir_all(regions_path(home.path())).unwrap();
    assert_eq!(
        refused(write_regions(home.path(), &other())),
        expected("a folder is where the file belongs")
    );
}

#[cfg(unix)]
#[test]
fn a_folder_that_takes_no_new_file_names_the_temporary_file_and_the_number() {
    let home = tempfile::tempdir().unwrap();
    write_regions(home.path(), &Regions::default()).unwrap();
    let before = fs::read(regions_path(home.path())).unwrap();
    let folder = home.path().join(".agentspace");
    let _read_only = ReadOnlyFolder::new(&folder);
    let Some(n) = refusal_of_a_new_file(&folder) else {
        return;
    };
    assert_eq!(
        refused(write_regions(home.path(), &other())),
        expected(&format!("the temporary file could not be made: {n}"))
    );
    assert_eq!(fs::read(regions_path(home.path())).unwrap(), before);
}

#[cfg(unix)]
#[test]
fn a_home_that_takes_no_new_folder_names_the_folder_and_the_number() {
    let home = tempfile::tempdir().unwrap();
    let _read_only = ReadOnlyFolder::new(home.path());
    let direct = fs::create_dir(home.path().join(".agentspace"));
    if direct.is_ok() {
        println!("Skipped: the system refuses this user nothing, as root");
        return;
    }
    let n = number_of(direct);
    assert_eq!(
        refused(write_regions(home.path(), &other())),
        expected(&format!("the folder could not be made: {n}"))
    );
}

#[cfg(windows)]
#[test]
fn a_file_that_another_holds_stays_in_use_and_names_the_number() {
    let home = tempfile::tempdir().unwrap();
    write_regions(home.path(), &Regions::default()).unwrap();
    let path = regions_path(home.path());
    let before = fs::read(&path).unwrap();
    let holder = hold_alone(&path);
    let n = number_of(fs::File::open(&path));
    assert_eq!(n, "Windows error 32");
    assert_eq!(
        refused(write_regions(home.path(), &other())),
        expected(&format!("the file stayed in use: {n}"))
    );
    drop(holder);
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[cfg(windows)]
#[test]
fn a_read_only_file_cannot_be_replaced_and_the_number_is_named() {
    let home = tempfile::tempdir().unwrap();
    write_regions(home.path(), &Regions::default()).unwrap();
    let path = regions_path(home.path());
    let before = fs::read(&path).unwrap();
    let _read_only = ReadOnlyFile::new(&path);
    let n = number_of(fs::OpenOptions::new().write(true).open(&path));
    assert_eq!(
        refused(write_regions(home.path(), &other())),
        expected(&format!("the file could not be replaced: {n}"))
    );
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[cfg(windows)]
#[test]
fn a_folder_with_a_deny_rule_names_the_temporary_file_and_the_number() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join(".agentspace");
    fs::create_dir(&folder).unwrap();
    let _deny = Deny::on(&folder, "WD");
    let n = number_of(fs::File::create_new(folder.join("probe")));
    assert_eq!(
        refused(write_regions(home.path(), &other())),
        expected(&format!("the temporary file could not be made: {n}"))
    );
}
