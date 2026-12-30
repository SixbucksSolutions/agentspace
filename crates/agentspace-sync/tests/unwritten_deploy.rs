//! The write of the host registry that a provisioning run starts with, refused (#0683; D252 A12;
//! src/deploy.rs, `write_hosts`): `agentspace: Cannot write <path>: <why>.`, with the system's own
//! number. The run ends at that write, before any call to AWS. Windows only, as every rig of a whole
//! run is.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
#![cfg(windows)]

mod common;
mod hostcalls;

use std::fs;
use std::path::{Path, PathBuf};

use common::hosts::{PROJECT, Seed};
use common::*;

/// The permissions that a path had, put back when this is dropped, whatever became of the test.
struct AsBefore(PathBuf, fs::Permissions);

impl AsBefore {
    /// Changes the permissions of `path` by `change`.
    fn after(path: &Path, change: impl FnOnce(&mut fs::Permissions)) -> AsBefore {
        let before = fs::metadata(path).unwrap().permissions();
        let mut now = before.clone();
        change(&mut now);
        fs::set_permissions(path, now).unwrap();
        AsBefore(path.to_path_buf(), before)
    }
}

impl Drop for AsBefore {
    fn drop(&mut self) {
        // A panic here would end the program when the test is already failing.
        let _ = fs::set_permissions(&self.0, self.1.clone());
    }
}

#[test]
fn a_read_only_registry_names_its_path_the_step_and_the_number() {
    let rig = Rig::new(false);
    rig.seed_hosts_box(Seed::new(PROJECT, "ready"), &[]);
    let path = rig.hosts_json_path();
    let _closed = AsBefore::after(&path, |p| p.set_readonly(true));
    rig.run(|rig| {
        let refusal = std::fs::OpenOptions::new()
            .write(true)
            .open(rig.hosts_json_path())
            .expect_err("The file is read-only");
        let n = refusal.raw_os_error().expect("The system gives a number");
        let say = rig.say();
        let f = rig.failure(rig.do_provision(&say, PROJECT), "provision");
        rig.same(
            "The failure's message",
            &f.message,
            &format!(
                "agentspace: Cannot write {}: the file could not be replaced: Windows error {n}.",
                rig.hosts_json_path().display()
            ),
        );
    });
}
