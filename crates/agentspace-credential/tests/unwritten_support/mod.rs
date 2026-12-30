//! What the `unwritten_*` tests of this crate share (#0683): the system's number for a refusal, taken
//! from a direct call that meets the same one, and the ways a refusal is made. Windows only.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
#![cfg(windows)]
#![allow(
    dead_code,
    reason = "Each test program makes only the refusals that its writer meets"
)]

use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use crate::common::icacls;

/// The number of the refusal that a direct call met, as a message names it. There is always one.
pub fn number_of<T>(direct: io::Result<T>) -> String {
    match direct {
        Ok(_) => panic!("The system did not refuse the direct call"),
        Err(e) => format!(
            "Windows error {}",
            e.raw_os_error().expect("The system gives a number")
        ),
    }
}

/// The number for a new file in `folder`.
pub fn refusal_of_a_new_file(folder: &Path) -> String {
    number_of(File::create_new(folder.join("probe")))
}

/// The number for a move of a new file over `target`. The new file is removed again.
pub fn refusal_of_a_move_over(target: &Path) -> String {
    let probe = target.with_file_name("probe");
    fs::write(&probe, b"probe").unwrap();
    let number = number_of(fs::rename(&probe, target));
    fs::remove_file(&probe).unwrap();
    number
}

/// An open of `path` that shares it with nobody.
pub fn hold_alone(path: &Path) -> File {
    OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path)
        .expect("The file must open")
}

/// An open of `path` that lets others read it, and neither replace nor delete it.
pub fn hold_against_a_move(path: &Path) -> File {
    OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(path)
        .expect("The file must open")
}

/// A deny rule for Everyone on a path, taken away again when this is dropped. `rights` are icacls'
/// own letters: `WD` refuses a new file in a folder, and `AD` a new folder.
pub struct Deny(PathBuf);

impl Deny {
    pub fn on(path: &Path, rights: &str) -> Deny {
        let rule = format!("*S-1-1-0:({rights})");
        let _said = icacls(path, &["/deny", &rule]);
        Deny(path.to_path_buf())
    }
}

impl Drop for Deny {
    fn drop(&mut self) {
        // A panic here would end the program when the test is already failing, so nothing is asserted.
        let _ = std::process::Command::new("icacls")
            .arg(&self.0)
            .args(["/remove:d", "*S-1-1-0"])
            .stdout(std::process::Stdio::null())
            .status();
    }
}

/// A message is agentspace's words and a number: it names no path.
pub fn assert_no_path(message: &str) {
    assert!(
        !message.contains('\\') && !message.contains('/'),
        "The message names a path"
    );
}
