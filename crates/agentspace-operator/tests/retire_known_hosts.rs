//! `retire`'s marks in agentspace's `known_hosts` (docs/operator.md, retire, step 9.2; D252 A11, #0682),
//! through the whole program over a real `ssh-keygen`, on every system. Each host here has no record, so
//! `retire` calls no AWS. The crate's own tests have the rest, the hosts with a record among them.
//!
//! These are in a process of their own, since they start programs (src/retire/tests.rs, the known-hosts
//! section, says why).

use agentspace_operator::run;
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier, Mutex, MutexGuard, PoisonError};

const KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIDtqJ7zOtqQtYqOo0CpvDXNlMV3HeJDpjrASKGLjdop8";

/// These tests run one at a time: on Linux a script that a test just wrote cannot be started while a child
/// another test forks still holds a duplicate of the handle it was written through.
fn alone() -> MutexGuard<'static, ()> {
    static ALONE: Mutex<()> = Mutex::new(());
    ALONE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A throwaway home whose `known_hosts` holds `text`.
fn home(text: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    fs::create_dir_all(home.path().join(".agentspace")).unwrap();
    fs::write(known_hosts(home.path()), text).unwrap();
    home
}

fn known_hosts(home: &Path) -> PathBuf {
    home.join(".agentspace").join("known_hosts")
}

fn text(home: &Path) -> String {
    fs::read_to_string(known_hosts(home)).unwrap()
}

/// The system folder, whose `ssh-keygen.exe` is the real one.
#[cfg(windows)]
fn system_root(_: &Path) -> PathBuf {
    std::env::var_os("SystemRoot").unwrap().into()
}

/// A system folder in the throwaway home, whose `ssh-keygen.exe` is a link to the real one.
#[cfg(unix)]
fn system_root(home: &Path) -> PathBuf {
    let root = home.join("system");
    let folder = root.join("System32").join("OpenSSH");
    fs::create_dir_all(&folder).unwrap();
    std::os::unix::fs::symlink("/usr/bin/ssh-keygen", folder.join("ssh-keygen.exe")).unwrap();
    root
}

/// A system folder whose `ssh-keygen.exe` is a shell script.
#[cfg(unix)]
fn system_root_with(home: &Path, script: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let root = home.join("stand-in");
    let folder = root.join("System32").join("OpenSSH");
    fs::create_dir_all(&folder).unwrap();
    let program = folder.join("ssh-keygen.exe");
    fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    root
}

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<u8>>>);

impl Write for Capture {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// `retire` of `project`'s `linux/arm64` host: its exit code and its stderr.
fn retire(home: &Path, system_root: &Path, project: &str) -> (i32, String) {
    let args = ["retire", "-Host", project, "-Confirm", project].map(str::to_string);
    let vars: [(&str, OsString); 3] = [
        ("USERPROFILE", home.into()),
        ("SystemRoot", system_root.into()),
        // No AWS call is made for a host with no record, and one would find no program.
        ("AGENTSPACE_AWS_CMD", home.join("no-such-program").into()),
    ];
    let lookup = |name: &str| {
        vars.iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.clone())
    };
    let err = Capture::default();
    let mut out = Vec::new();
    let code = run(&args, &lookup, &mut out, Box::new(err.clone()));
    assert!(out.is_empty(), "Nothing goes to stdout");
    let err = String::from_utf8(err.0.lock().unwrap().clone()).unwrap();
    (code, err)
}

fn removed(project: &str) -> String {
    format!("Host '{project}' had no record; removed the laptop files it left.\n")
}

/// #0628: hosts of one home retired at once, while another program appends lines as ssh does.
#[test]
fn eight_retires_at_once_all_end_well_and_no_other_line_is_lost() {
    let _alone = alone();
    const RETIRES: usize = 8;
    let mut before = Vec::new();
    let mut after = Vec::new();
    for n in 0..RETIRES {
        for kept in 0..4 {
            let line = format!("agentspace-host.kept{n}-{kept} {KEY}\r\n");
            before.push(line.clone());
            after.push(line);
        }
        before.push(format!("agentspace-host.demo{n} {KEY}\n"));
        after.push(format!("#gentspace-host.demo{n} {KEY}\n"));
    }
    let home = home(&before.concat());
    fs::write(
        known_hosts(home.path()).with_file_name("known_hosts.old"),
        b"x",
    )
    .unwrap();
    let root = system_root(home.path());
    let start = Barrier::new(RETIRES);
    let done = AtomicBool::new(false);
    let added = std::thread::scope(|s| {
        let retires: Vec<_> = (0..RETIRES)
            .map(|n| {
                let (home, root, start) = (home.path(), &root, &start);
                s.spawn(move || {
                    start.wait();
                    retire(home, root, &format!("demo{n}"))
                })
            })
            .collect();
        let ssh = s.spawn(|| {
            let mut added = Vec::new();
            while !done.load(Ordering::SeqCst) {
                let line = format!("agentspace-host.new{} {KEY}\n", added.len());
                // On Windows it cannot be opened while an `ssh-keygen` reads it.
                let from = std::time::Instant::now();
                let mut file = loop {
                    let opened = fs::OpenOptions::new()
                        .append(true)
                        .open(known_hosts(home.path()));
                    if let Ok(file) = opened {
                        break file;
                    }
                    assert!(from.elapsed().as_secs() < 60, "The file is let go of");
                    std::thread::yield_now();
                };
                file.write_all(line.as_bytes()).unwrap();
                drop(file); // As ssh closes it at once: nobody reads the file while it is open to write.
                added.push(line);
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            added
        });
        let ends: Vec<_> = retires.into_iter().map(|r| r.join()).collect();
        done.store(true, Ordering::SeqCst);
        for (n, end) in ends.into_iter().enumerate() {
            assert_eq!(end.unwrap(), (0, removed(&format!("demo{n}"))));
        }
        ssh.join().unwrap()
    });
    after.extend(added);
    assert!(
        text(home.path()) == after.concat(),
        "Every other line is there, whole and in its place"
    );
    let left: Vec<_> = fs::read_dir(home.path().join(".agentspace"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .filter(|n| n.to_str().unwrap().starts_with("known_hosts"))
        .collect();
    assert_eq!(
        left,
        ["known_hosts"],
        "No copy is left beside it, an old one included"
    );
}

/// Each line of the host, and no line of a host whose name begins with its name, is a comment by its
/// first byte alone. A rerun after a run that ended between two marks does the rest.
#[test]
fn the_first_byte_of_each_line_of_the_host_is_all_that_changes() {
    let _alone = alone();
    let other = format!("agentspace-host.demo.linux-amd64 {KEY}\n");
    let mine = format!("agentspace-host.demo {KEY}");
    let done = format!("#gentspace-host.demo {KEY}");
    let before = format!("{done}\r\n{mine}\r\n{other}{mine}");
    let after = format!("{done}\r\n{done}\r\n{other}{done}");
    let home = home(&before);
    let root = system_root(home.path());
    assert_eq!(retire(home.path(), &root, "demo"), (0, removed("demo")));
    assert_eq!(text(home.path()), after);
    // The real `ssh-keygen` finds the host no more, and nothing is left to do.
    let nothing = "Host 'demo' has no record; there is nothing to retire.\n";
    assert_eq!(retire(home.path(), &root, "demo"), (0, nothing.to_string()));
    assert_eq!(text(home.path()), after);
}

/// Windows' `ssh-keygen` and ssh cannot open the file while another program can write to it, so it is not held
/// while one runs: an `ssh-keygen` that finds its parent with the file open fails here.
#[cfg(target_os = "linux")]
#[test]
fn the_file_is_not_held_while_ssh_keygen_runs() {
    let _alone = alone();
    let home = home(&format!("agentspace-host.demo {KEY}\n"));
    let file = fs::canonicalize(known_hosts(home.path())).unwrap();
    let script = format!(
        "for f in /proc/$PPID/fd/*; do\n  [ \"$(readlink \"$f\")\" = '{}' ] && exit 9\ndone\nexec /usr/bin/ssh-keygen \"$@\"",
        file.display()
    );
    let root = system_root_with(home.path(), &script);
    assert_eq!(retire(home.path(), &root, "demo"), (0, removed("demo")));
    assert_eq!(text(home.path()), format!("#gentspace-host.demo {KEY}\n"));
}

/// An `-F` that could not read the file, as when an ssh was adding a key to it, is asked again.
#[cfg(unix)]
#[test]
fn a_look_that_fails_for_a_moment_is_tried_again() {
    let _alone = alone();
    let home = home(&format!("agentspace-host.demo {KEY}\n"));
    let once = home.path().join("asked");
    let script = format!(
        "[ -f '{0}' ] && exec /usr/bin/ssh-keygen \"$@\"\n: > '{0}'\necho 'do_known_hosts: hostkeys_foreach: Permission denied' >&2\nexit 255",
        once.display()
    );
    let root = system_root_with(home.path(), &script);
    assert_eq!(retire(home.path(), &root, "demo"), (0, removed("demo")));
    assert_eq!(text(home.path()), format!("#gentspace-host.demo {KEY}\n"));
}

/// A line that is never where `-F` found it fails `retire` after 10 seconds, and no other line is marked.
#[cfg(unix)]
#[test]
fn a_line_that_keeps_moving_fails_retire_and_no_other_is_marked() {
    let _alone = alone();
    let lines = format!("agentspace-host.other {KEY}\nagentspace-host.demo {KEY}\n");
    let home = home(&lines);
    let script = format!(
        "printf '# Host agentspace-host.demo found: line 1 \\nagentspace-host.demo {KEY}\\n'"
    );
    let root = system_root_with(home.path(), &script);
    let (code, err) = retire(home.path(), &root, "demo");
    assert_eq!(code, 1);
    assert!(
        err.starts_with(
            "agentspace: Could not remove the host key of 'agentspace-host.demo' from "
        ) && err.ends_with(": another program keeps changing the file\n"),
        "The failure has another form"
    );
    assert_eq!(text(home.path()), lines);
}

/// An `-F` that says it found a line, and not which, is never taken for one that found none.
#[cfg(unix)]
#[test]
fn an_ssh_keygen_that_names_no_line_fails_retire_and_marks_none() {
    let _alone = alone();
    let line = format!("agentspace-host.demo {KEY}\n");
    let home = home(&line);
    let root = system_root_with(home.path(), "echo 'Found it'");
    let (code, err) = retire(home.path(), &root, "demo");
    assert_eq!(code, 1);
    assert!(
        err.starts_with(
            "agentspace: Could not remove the host key of 'agentspace-host.demo' from "
        ) && err.ends_with(": ssh-keygen -F did not say which line it found\n"),
        "The failure has another form"
    );
    assert_eq!(text(home.path()), line);
}
