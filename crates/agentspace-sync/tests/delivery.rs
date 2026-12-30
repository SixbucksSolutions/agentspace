//! What one connection sends a host (src/delivery.rs; docs/operator.md, The set-up over two connections; #0652),
//! with a shell script as its ssh and its scp. The module is compiled here by itself, since it is no part of the
//! crate's public API. What a whole command makes of it is in sync_and_bootstrap.rs and two_connections.rs.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! **There is one test**, since a script that is written while another thread starts a program can be refused as a
//! file that is still open for writing.

#![cfg(unix)]

#[path = "../src/delivery.rs"]
#[expect(
    dead_code,
    reason = "The library finds the real scp with the rest of it, and this program is given a stand-in"
)]
mod delivery;

/// What the module takes from its crate.
mod files {
    use agentspace_operator_api::{CallerFailure, Failure};

    pub(crate) fn cannot_write_for(path: &std::path::Path, e: &std::io::Error) -> Failure {
        Failure {
            message: format!(
                "agentspace: Cannot write {}: {:?}.",
                path.display(),
                e.raw_os_error()
            ),
            caller: CallerFailure::CouldNotReach,
        }
    }
}

mod steps {
    pub(crate) const CLEAR_FORWARDS: &str = "ClearAllForwardings=yes";
}

const PROCESS_ENV: fn(&str) -> Option<std::ffi::OsString> = |name| std::env::var_os(name);

fn step_failed(message: &str) -> agentspace_operator_api::Failure {
    agentspace_operator_api::Failure {
        message: message.to_string(),
        caller: agentspace_operator_api::CallerFailure::CouldNotReach,
    }
}

use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;

use agentspace_run::Program;
use delivery::{Connection, Started, start};

const OPTIONS: &str = "-o ClearAllForwardings=yes -o ConnectTimeout=120";
const COPY: &str = ".agentspace-setup-k7m2p9x4q1.tgz";

/// A program at `path` that adds its arguments to `log`, writes what `more` says, and exits `code`.
fn program(path: &Path, log: &Path, more: &str, code: u8) -> Program {
    let name = path.file_name().unwrap().to_string_lossy();
    let log = log.display();
    std::fs::write(
        path,
        format!("#!/bin/sh\necho \"{name} $*\" >>'{log}'\n{more}\nexit {code}\n"),
    )
    .unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    Program::default(path.to_path_buf())
}

fn reached<'a>(ssh: &'a Program, scp: &'a Program, folder: &'a Path) -> Connection<'a> {
    Connection {
        ssh,
        scp,
        alias: "agentspace-host.sample",
        folder,
    }
}

#[test]
fn a_connection_sends_its_bytes_on_stdin_or_as_a_file() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("folder");
    std::fs::create_dir(&folder).unwrap();
    let log = home.path().join("log");
    let taken = home.path().join("taken");
    // More than a pipe holds, so a write that the ssh does not read is one that waits.
    let bytes = Arc::new(vec![b'x'; 300_000]);
    let ssh = program(&home.path().join("ssh"), &log, "wc -c | tr -d ' '", 0);
    // The scp keeps what it was given, and finds the local file whole.
    let keep = format!("cp \"$6\" '{}'", taken.display());
    let scp = program(&home.path().join("scp"), &log, &keep, 0);
    let said = || {
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        let _ = std::fs::remove_file(&log);
        text
    };
    let left = || std::fs::read_dir(&folder).unwrap().count();
    let read = |started: Started| {
        let Started::Ssh(mut child) = started else {
            panic!("no ssh was started");
        };
        let mut out = String::new();
        child
            .stdout
            .take()
            .unwrap()
            .read_to_string(&mut out)
            .unwrap();
        assert!(child.wait().unwrap().success());
        out
    };
    let send = |on: &Connection<'_>, copy| {
        start(
            on,
            copy,
            "the command",
            Arc::clone(&bytes),
            Stdio::piped(),
            None,
        )
    };

    // On stdin: one ssh, which is given every byte, and no scp.
    let out = read(send(&reached(&ssh, &scp, &folder), None).unwrap());
    assert_eq!(out, "300000\n");
    let ssh_line = format!("ssh {OPTIONS} agentspace-host.sample the command\n");
    assert_eq!(said(), ssh_line);

    // As a file: one scp, then one ssh with nothing on its stdin, and no local file is left.
    let out = read(send(&reached(&ssh, &scp, &folder), Some(COPY)).unwrap());
    assert_eq!(out, "0\n");
    let scp_line = format!(
        "scp {OPTIONS} -q {} agentspace-host.sample:{COPY}\n",
        folder.join(COPY).display()
    );
    assert_eq!(said(), format!("{scp_line}{ssh_line}"));
    assert!(std::fs::read(&taken).unwrap() == *bytes);
    assert_eq!(left(), 0);

    // On Windows the second copy is made even if the first connection fails before begun.
    // A disconnected sender MUST leave no ssh behind the copy (D255 H5).
    let (install, ready) = std::sync::mpsc::sync_channel(1);
    drop(install);
    let stopped = start(
        &reached(&ssh, &scp, &folder),
        Some(COPY),
        "the command",
        Arc::clone(&bytes),
        Stdio::piped(),
        Some(ready),
    );
    if let Ok(started) = stopped {
        read(started);
        panic!("The CLI install started without the first connection's signal");
    }
    assert_eq!(said(), scp_line);
    assert_eq!(left(), 0);

    // An scp that ends in any other way is a lost connection, whatever its code is, and no ssh is started.
    for code in [1, 255] {
        let lost = program(&home.path().join("scp"), &log, "", code);
        let started = send(&reached(&ssh, &lost, &folder), Some(COPY)).unwrap();
        let Started::Lost(how) = started else {
            panic!("an ssh was started after exit code {code}");
        };
        assert_eq!(how, format!("ended with exit code {code}"));
        assert_eq!(said(), scp_line);
        assert_eq!(left(), 0);
    }
    let killed = program(&home.path().join("scp"), &log, "kill -9 $$", 0);
    let started = send(&reached(&ssh, &killed, &folder), Some(COPY)).unwrap();
    assert!(matches!(started, Started::Lost(how) if how == "ended"));
    said();
    let scp = program(&home.path().join("scp"), &log, &keep, 0);

    // A program that cannot be started is a failure in the words of the one who found it, and leaves no file.
    let missing = Program::default(home.path().join("missing"));
    for (ssh, scp, copy) in [
        (&ssh, &missing, Some(COPY)),
        (&missing, &scp, Some(COPY)),
        (&missing, &missing, None),
    ] {
        let failure = send(&reached(ssh, scp, &folder), copy).err().unwrap();
        assert_eq!(failure.message, missing.cannot_start);
        assert_eq!(left(), 0);
    }

    // So is a local file that cannot be written, and then nothing is started.
    said();
    let nowhere = home.path().join("nowhere");
    let failure = send(&reached(&ssh, &scp, &nowhere), Some(COPY))
        .err()
        .unwrap();
    assert_eq!(
        failure.message,
        // ENOENT, for a folder that is not there.
        format!(
            "agentspace: Cannot write {}: Some(2).",
            nowhere.join(COPY).display()
        )
    );
    assert_eq!(said(), "");
}
