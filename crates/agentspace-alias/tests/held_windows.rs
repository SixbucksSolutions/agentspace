//! An alias file that another program has open, on Windows (docs/state.md, "Replacing a file"; #0681): the
//! delete and the replace wait for it. One test runs the system's own ssh, which reads every file of
//! `agentspace.d` as it starts and connects nowhere (`ssh -G`).
//!
//! Every path is in a throwaway folder. RFC 2119 keywords, and the capitals are load-bearing.

#![cfg(windows)]

use std::fs::{self, File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use agentspace_alias::{AliasFailureKind, remove_alias, write_alias};

const ID: &str = "3f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";
const ALIAS: &str = "agentspace-p-3f2a9c1e";

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let path =
            std::env::temp_dir().join(format!("agentspace-held-{name}-{}", std::process::id()));
        fs::create_dir_all(path.join("agentspace.d")).unwrap();
        Folder(path)
    }

    fn alias(&self) -> PathBuf {
        self.0.join("agentspace.d").join(ALIAS)
    }

    fn write(&self, more: &str) {
        write_alias(&self.0, ALIAS, ID, &bytes(more)).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// An alias file of the lease that ssh can read, and that names no host to connect to.
fn bytes(more: &str) -> Vec<u8> {
    format!("# agentspace lease {ID}; {more}\nHost {ALIAS}\n    HostName 127.0.0.1\n").into_bytes()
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
fn an_alias_file_that_is_open_for_a_moment_is_deleted_and_replaced_once_it_is_free() {
    let folder = Folder::new("moment");
    for replace in [false, true] {
        folder.write("first");
        let held = hold(&folder.alias());
        let began = Instant::now();
        std::thread::scope(|scope| {
            let _ = scope.spawn(move || {
                std::thread::sleep(Duration::from_millis(400));
                drop(held);
            });
            if replace {
                write_alias(&folder.0, ALIAS, ID, &bytes("second")).unwrap();
                assert_eq!(fs::read(folder.alias()).unwrap(), bytes("second"));
            } else {
                remove_alias(&folder.0, ALIAS, ID).unwrap();
                assert!(!folder.alias().exists());
            }
        });
        let took = began.elapsed();
        assert!(took >= Duration::from_millis(300), "{replace}: {took:?}");
    }
}

#[test]
fn an_alias_file_that_stays_open_fails_after_ten_seconds_with_the_systems_number() {
    let folder = Folder::new("stays");
    folder.write("first");
    let held = hold(&folder.alias());
    let began = Instant::now();
    // On a thread of its own, since the time is counted for each.
    let refused = std::thread::scope(|scope| {
        scope
            .spawn(|| remove_alias(&folder.0, ALIAS, ID))
            .join()
            .unwrap()
    })
    .unwrap_err();
    let took = began.elapsed();
    drop(held);
    assert_eq!(refused.kind, AliasFailureKind::Io);
    assert_eq!(
        refused.message,
        "the host alias file could not be deleted: Windows error 32"
    );
    assert_eq!(refused.number(), Some("Windows error 32"));
    assert!(
        took >= Duration::from_secs(10) && took < Duration::from_secs(30),
        "{took:?}"
    );
}

/// The fault as it was met on a laptop with many ssh at work: a release's delete at the moment that some
/// other ssh starts.
// Plant: hd1-one-try.
#[test]
fn no_delete_or_replace_fails_beside_real_ssh_starts() {
    const ROUNDS: u32 = 400;
    let folder = Folder::new("ssh");
    // Other leases' alias files, which each ssh reads too.
    for n in 0..20 {
        let other = folder.0.join("agentspace.d").join(format!("other-{n}"));
        fs::write(
            other,
            format!("Host other-{n}\n    HostName 127.0.0.1\n").repeat(20),
        )
        .unwrap();
    }
    let config = folder.0.join("top");
    let all = folder.0.join("agentspace.d").join("*");
    fs::write(
        &config,
        format!("Include \"{}\"\n", all.to_string_lossy().replace('\\', "/")),
    )
    .unwrap();
    let ssh = format!(
        "{}\\System32\\OpenSSH\\ssh.exe",
        std::env::var("SystemRoot").unwrap()
    );
    let (done, starts) = (AtomicBool::new(false), AtomicU32::new(0));
    let (mut deletes, mut replaces) = (0, 0);
    std::thread::scope(|scope| {
        for _ in 0..6 {
            let _ = scope.spawn(|| {
                while !done.load(Ordering::SeqCst) {
                    // A start can find a file that has just gone, and then says so and ends: its exit is
                    // not this test's.
                    let _ = Command::new(&ssh)
                        .env("USERPROFILE", &folder.0)
                        .args(["-G", "-F"])
                        .arg(&config)
                        .arg("other-1")
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status()
                        .unwrap();
                    let _ = starts.fetch_add(1, Ordering::SeqCst);
                }
            });
        }
        for n in 0..ROUNDS {
            for more in ["first", "second"] {
                let written = write_alias(&folder.0, ALIAS, ID, &bytes(&format!("{more} {n}")));
                replaces += u32::from(written.is_err());
            }
            deletes += u32::from(remove_alias(&folder.0, ALIAS, ID).is_err());
        }
        done.store(true, Ordering::SeqCst);
    });
    let starts = starts.load(Ordering::SeqCst);
    println!(
        "Beside {starts} starts of ssh: of {ROUNDS} deletes {deletes} failed, of {} writes {replaces}",
        ROUNDS * 2
    );
    assert!(starts >= 20, "Only {starts} starts, which shows nothing");
    assert_eq!(
        (deletes, replaces),
        (0, 0),
        "Beside {starts} starts, of {ROUNDS} rounds"
    );
}
