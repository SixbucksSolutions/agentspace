//! What the `unwritten_*` tests of this crate share (#0683): the system's number for a refusal, taken
//! from a direct call that meets the same one, and the ways a refusal is made.
#![allow(
    dead_code,
    reason = "Each test program makes only the refusals that its writer meets"
)]

use std::io;
use std::path::{Path, PathBuf};

/// `error <n>`, as a message names the system's number here.
pub fn numbered(code: i32) -> String {
    if cfg!(windows) {
        format!("Windows error {code}")
    } else {
        format!("error {code}")
    }
}

/// The number of the refusal that a direct call met. There is always one.
pub fn number_of<T>(direct: io::Result<T>) -> String {
    match direct {
        Ok(_) => panic!("The system did not refuse the direct call"),
        Err(e) => numbered(e.raw_os_error().expect("The system gives a number")),
    }
}

/// A folder that refuses new files and deletions (mode 0555), writable again when this is dropped.
#[cfg(unix)]
pub struct ReadOnlyFolder(PathBuf);

#[cfg(unix)]
impl ReadOnlyFolder {
    pub fn new(path: &Path) -> ReadOnlyFolder {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o555)).unwrap();
        ReadOnlyFolder(path.to_path_buf())
    }
}

#[cfg(unix)]
impl Drop for ReadOnlyFolder {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
    }
}

/// The number for a new file in `folder`, which is read-only, or `None` with a printed line when the
/// system does not refuse this user, as it does not refuse root.
#[cfg(unix)]
pub fn refusal_of_a_new_file(folder: &Path) -> Option<String> {
    let probe = folder.join("probe");
    match std::fs::File::create_new(&probe) {
        Ok(_) => {
            println!("Skipped: the system refuses this user nothing, as root");
            None
        }
        direct => Some(number_of(direct)),
    }
}

/// An open of `path` that shares it with nobody.
#[cfg(windows)]
pub fn hold_alone(path: &Path) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path)
        .expect("The file must open")
}

/// A file made read-only, writable again when this is dropped.
#[cfg(windows)]
pub struct ReadOnlyFile(PathBuf);

#[cfg(windows)]
impl ReadOnlyFile {
    pub fn new(path: &Path) -> ReadOnlyFile {
        set_read_only(path, true);
        ReadOnlyFile(path.to_path_buf())
    }
}

#[cfg(windows)]
impl Drop for ReadOnlyFile {
    fn drop(&mut self) {
        set_read_only(&self.0, false);
    }
}

#[cfg(windows)]
fn set_read_only(path: &Path, on: bool) {
    let mut permissions = std::fs::metadata(path).unwrap().permissions();
    permissions.set_readonly(on);
    std::fs::set_permissions(path, permissions).unwrap();
}

/// A deny rule for Everyone on a path, taken away again when this is dropped. `rights` are icacls'
/// own letters: `WD` refuses a new file in a folder, and `AD` a new folder.
#[cfg(windows)]
pub struct Deny(PathBuf);

#[cfg(windows)]
impl Deny {
    pub fn on(path: &Path, rights: &str) -> Deny {
        let rule = format!("*S-1-1-0:({rights})");
        assert!(icacls(path, &["/deny", &rule]), "icacls must set the rule");
        Deny(path.to_path_buf())
    }
}

#[cfg(windows)]
impl Drop for Deny {
    fn drop(&mut self) {
        let _ = icacls(&self.0, &["/remove:d", "*S-1-1-0"]);
    }
}

#[cfg(windows)]
fn icacls(path: &Path, args: &[&str]) -> bool {
    std::process::Command::new("icacls")
        .arg(path)
        .args(args)
        .stdout(std::process::Stdio::null())
        .status()
        .expect("icacls must run")
        .success()
}
