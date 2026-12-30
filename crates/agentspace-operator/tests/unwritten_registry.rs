//! A host registry that cannot be written or locked: `agentspace: Cannot write <path>: <why>.`, with
//! the system's own number (#0683; D252 A12), through the registry's cache of a host's instance ID. In
//! each test the system itself refuses, and the number is the one that a direct call gets from the same
//! refusal. Every file is in a throwaway home.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.

use std::fs;
use std::io;
use std::path::Path;

use agentspace_box::cache_bytes;
use agentspace_hosts::{Host, HostState, Hosts, hosts_lock_path, hosts_path};
use agentspace_operator::{HostCache, HostKey, InstanceIdCache};

const INSTANCE: &str = "i-0123456789abcdef0";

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

/// A throwaway home whose registry holds one `ready` host of `demo` with no instance ID.
fn home() -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    let held = agentspace_hosts::lock(home.path()).unwrap();
    let hosts = Hosts {
        hosts: vec![Host::new(&HostKey::linux_arm64("demo"), HostState::Ready)],
    };
    agentspace_hosts::write(home.path(), &hosts, &held).unwrap();
    drop(held);
    home
}

/// The message of the cache's write of an instance ID, which was refused.
fn refused(home: &Path) -> String {
    let cache = HostCache::new(home, "demo");
    cache
        .write(&cache_bytes(INSTANCE))
        .expect_err("The write was refused")
        .message
}

#[test]
fn a_lock_that_cannot_be_opened_names_the_locks_path_and_why() {
    let home = home();
    let lock = hosts_lock_path(home.path());
    fs::remove_file(&lock).unwrap();
    fs::create_dir(&lock).unwrap();
    assert_eq!(
        refused(home.path()),
        format!(
            "agentspace: Cannot write {}: the lock file could not be opened.",
            lock.display()
        )
    );
}

#[cfg(unix)]
#[test]
fn a_folder_that_takes_no_new_file_names_the_registry_the_step_and_the_number() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &Path, mode| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    let home = home();
    let registry = hosts_path(home.path());
    let folder = registry.parent().unwrap();
    let before = fs::read(&registry).unwrap();
    mode(folder, 0o555);
    let direct = fs::File::create_new(folder.join("probe"));
    if direct.is_ok() {
        mode(folder, 0o755);
        println!("Skipped: the system refuses this user nothing, as root");
        return;
    }
    let n = number_of(direct);
    let message = refused(home.path());
    mode(folder, 0o755);
    assert_eq!(
        message,
        format!(
            "agentspace: Cannot write {}: the temporary file could not be made: {n}.",
            registry.display()
        )
    );
    assert_eq!(fs::read(&registry).unwrap(), before);
}

#[cfg(windows)]
#[expect(
    clippy::permissions_set_readonly_false,
    reason = "Windows alone, where it clears the attribute and nothing else"
)]
#[test]
fn a_read_only_registry_names_its_path_the_step_and_the_number() {
    let home = home();
    let registry = hosts_path(home.path());
    let before = fs::read(&registry).unwrap();
    let mut permissions = fs::metadata(&registry).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&registry, permissions.clone()).unwrap();
    let n = number_of(fs::OpenOptions::new().write(true).open(&registry));
    let message = refused(home.path());
    permissions.set_readonly(false);
    fs::set_permissions(&registry, permissions).unwrap();
    assert_eq!(
        message,
        format!(
            "agentspace: Cannot write {}: the file could not be replaced: {n}.",
            registry.display()
        )
    );
    assert_eq!(fs::read(&registry).unwrap(), before);
}
