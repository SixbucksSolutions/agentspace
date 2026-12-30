//! A folder that cannot be made says the system's own number (#0683; D252 A12), in each lock that makes
//! its folder first. The system itself refuses the folder, and the number is the one that a direct call
//! gets from the same refusal. Every file is in a throwaway home.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use agentspace_hosts::{lock, try_guard_lock, try_lock, try_run_lock};

/// The number of the refusal that a direct call met, as a message names it.
fn number_of<T>(direct: io::Result<T>) -> String {
    let code = match direct {
        Ok(_) => panic!("The system did not refuse the direct call"),
        Err(e) => e.raw_os_error().expect("The system gives a number"),
    };
    if cfg!(windows) {
        format!("Windows error {code}")
    } else {
        format!("error {code}")
    }
}

/// A folder that takes no new folder, as it was again when this is dropped: mode 0555, or on Windows a
/// deny rule for Everyone.
struct NoNewFolder(PathBuf);

impl NoNewFolder {
    fn on(path: &Path) -> NoNewFolder {
        assert!(set(path, true), "The folder must be closed");
        NoNewFolder(path.to_path_buf())
    }
}

impl Drop for NoNewFolder {
    fn drop(&mut self) {
        // A panic here would end the program when the test is already failing.
        let _ = set(&self.0, false);
    }
}

#[cfg(unix)]
fn set(path: &Path, refuses: bool) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let mode = if refuses { 0o555 } else { 0o755 };
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).is_ok()
}

#[cfg(windows)]
fn set(path: &Path, refuses: bool) -> bool {
    let args: &[&str] = if refuses {
        &["/deny", "*S-1-1-0:(AD)"]
    } else {
        &["/remove:d", "*S-1-1-0"]
    };
    std::process::Command::new("icacls")
        .arg(path)
        .args(args)
        .stdout(std::process::Stdio::null())
        .status()
        .is_ok_and(|done| done.success())
}

/// Runs `check` with a home that takes no new folder and the number of that refusal. The system refuses
/// root nothing, so there it is skipped with a line.
fn in_a_refusing_home(check: impl FnOnce(&Path, &str)) {
    let home = tempfile::tempdir().unwrap();
    let _refusing = NoNewFolder::on(home.path());
    let direct = fs::create_dir(home.path().join(".agentspace"));
    if direct.is_ok() {
        println!("Skipped: the system refuses this user nothing, as root");
        return;
    }
    let number = number_of(direct);
    check(home.path(), &number);
}

#[test]
fn the_registrys_lock_names_the_number() {
    in_a_refusing_home(|home, n| {
        let want =
            format!("The host registry could not be locked: the folder could not be made: {n}.");
        assert_eq!(lock(home).unwrap_err().to_string(), want);
        assert_eq!(try_lock(home).unwrap_err().to_string(), want);
    });
}

#[test]
fn a_runs_lock_names_the_number() {
    in_a_refusing_home(|home, n| {
        let failure = try_run_lock(home, "demo").expect_err("No folder, no lock");
        assert_eq!(
            failure.to_string(),
            format!(
                "The provisioning run's lock could not be taken: the folder could not be made: {n}."
            )
        );
    });
}

#[test]
fn the_guards_lock_names_the_number() {
    in_a_refusing_home(|home, n| {
        let failure = try_guard_lock(home).expect_err("No folder, no lock");
        assert_eq!(
            failure.to_string(),
            format!("The guard's lock could not be taken: the folder could not be made: {n}.")
        );
    });
}

/// A refusal that needs no rule of access, and so is met by root too: a name longer than the file system
/// takes.
#[test]
fn a_home_whose_name_is_too_long_names_the_number() {
    let home = tempfile::tempdir().unwrap();
    let long = home.path().join("x".repeat(300));
    let n = number_of(fs::create_dir_all(long.join(".agentspace")));
    assert_eq!(
        lock(&long).unwrap_err().to_string(),
        format!("The host registry could not be locked: the folder could not be made: {n}.")
    );
}
