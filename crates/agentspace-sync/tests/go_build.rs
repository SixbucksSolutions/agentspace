//! `sync`'s localswim build (`src/go.rs`; gap FB-14), starting a stand-in `go`.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **These tests MUST NOT be in the library's test binary** (D162 R2, #0595). Until its exec a started child holds
//!   a duplicate of every descriptor open in its process, a lock that another test holds included, so that
//!   test's next look finds the lock held (#0402).
//! - **Each MUST hold [`alone`] while it writes and starts its stand-ins.** A child that another thread starts while
//!   a stand-in is being written holds it open for writing until its exec, and Linux refuses to start a file
//!   held so, with ETXTBSY (#0361, #0378).
//! - **The code under test is the library's own source**, compiled into this binary by its path, since it is
//!   private to the library. Its own tests run here too, and start nothing.
//! - No real `go` is run.

#[expect(dead_code, reason = "What the library alone uses is unused here")]
#[path = "../src/go.rs"]
mod go;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};

use agentspace_operator_api::{HostPlatform, LocalswimTarget};

use go::{build, build_command};

/// Holds every other test here back. A test that failed while it held this harms no other.
fn alone() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A stand-in `name` in `dir` whose body is `body`: `name.cmd` on Windows, and elsewhere `name`, a `/bin/sh`
/// script with its mode set to run.
fn stand_in(dir: &Path, name: &str, body: &str) -> PathBuf {
    #[cfg(windows)]
    {
        let path = dir.join(format!("{name}.cmd"));
        std::fs::write(&path, body).unwrap();
        path
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }
}

/// A stand-in that exits with `code`.
fn exits(dir: &Path, name: &str, code: i32) -> PathBuf {
    let body = if cfg!(windows) {
        format!("@exit /b {code}\r\n")
    } else {
        format!("exit {code}")
    };
    stand_in(dir, name, &body)
}

fn run(command: &mut Command) -> ExitStatus {
    command.status().expect("The stand-in runs")
}

/// The localswim target of `platform`'s sync row.
fn target_of(platform: &dyn HostPlatform) -> LocalswimTarget {
    platform.sync_plan().unwrap().localswim
}

/// `linux/arm64`'s target, every host's before v0.12.
fn arm64() -> LocalswimTarget {
    target_of(&agentspace_platforms::LINUX_ARM64)
}

/// FB-14's command line, folder and variables, and the environment rules: a `go` stand-in
/// records what it saw. A `*_POSIX_FD_STATE` variable set on the command is gone.
#[test]
fn the_build_is_exactly_fb14s_with_the_operators_environment() {
    let _alone = alone();
    let dir = tempfile::tempdir().unwrap();
    let checkout = dir.path().join("localswim");
    std::fs::create_dir_all(&checkout).unwrap();
    let record = dir.path().join("record.txt");
    let body = if cfg!(windows) {
        format!(
            "@echo off\r\n\
             > \"{r}\" echo cwd=%CD%\r\n\
             >> \"{r}\" echo args=%*\r\n\
             >> \"{r}\" echo goos=%GOOS% goarch=%GOARCH% cgo=%CGO_ENABLED%\r\n\
             >> \"{r}\" echo nested=%AGENTSPACE_NESTED%\r\n\
             if defined ABC_POSIX_FD_STATE (>> \"{r}\" echo fd=set) else (>> \"{r}\" echo fd=unset)\r\n\
             exit /b 0",
            r = record.display()
        )
    } else {
        format!(
            "{{ echo \"cwd=$(pwd)\"; echo \"args=$*\"; \
             echo \"goos=$GOOS goarch=$GOARCH cgo=$CGO_ENABLED\"; \
             echo \"nested=$AGENTSPACE_NESTED\"; \
             if [ -n \"${{ABC_POSIX_FD_STATE+x}}\" ]; then echo fd=set; else echo fd=unset; fi; }} > '{}'",
            record.display()
        )
    };
    let go = stand_in(dir.path(), "go", &body);
    let out = dir.path().join("out").join("localswim-linux-arm64");
    let mut cmd = Command::new(&go);
    cmd.env("ABC_POSIX_FD_STATE", "x");
    let status = run(build_command(cmd, &checkout, &out, &arm64()).stdout(Stdio::null()));
    assert!(status.success());
    let got = std::fs::read_to_string(&record).unwrap();
    let lines: Vec<&str> = got.lines().map(str::trim_end).collect();
    let cwd = lines[0].strip_prefix("cwd=").unwrap();
    assert_eq!(
        std::fs::canonicalize(cwd).unwrap(),
        std::fs::canonicalize(&checkout).unwrap()
    );
    // cmd.exe's `%*` shows the quotes Rust puts around a batch file's argument; a program
    // receives the path whole without them.
    assert_eq!(
        lines[1].replace('"', ""),
        format!(
            "args=build -trimpath -ldflags=-s -w -o {} ./cmd/localswim",
            out.display()
        )
    );
    assert_eq!(lines[2], "goos=linux goarch=arm64 cgo=0");
    assert_eq!(lines[3], "nested=1");
    assert_eq!(lines[4], "fd=unset");
}

#[test]
fn a_failed_or_unstartable_build_is_false() {
    let _alone = alone();
    let dir = tempfile::tempdir().unwrap();
    let go = exits(dir.path(), "go", 3);
    assert!(!build(&go, dir.path(), &dir.path().join("o"), &arm64()));
    assert!(!build(
        &dir.path().join("missing"),
        dir.path(),
        &dir.path().join("o"),
        &arm64()
    ));
    let ok = exits(dir.path(), "go2", 0);
    assert!(build(&ok, dir.path(), &dir.path().join("o"), &arm64()));
}

/// The build takes its target's `GOOS` and `GOARCH`, each host's own (D94): `linux/amd64`'s
/// and `windows/amd64`'s, beside `linux/arm64`'s above. A stand-in `go` records them.
#[test]
fn the_build_takes_the_targets_goos_and_goarch() {
    let _alone = alone();
    let dir = tempfile::tempdir().unwrap();
    let checkout = dir.path().join("localswim");
    std::fs::create_dir_all(&checkout).unwrap();
    let record = dir.path().join("record.txt");
    let body = if cfg!(windows) {
        format!(
            "@echo off\r\n> \"{r}\" echo goos=%GOOS% goarch=%GOARCH% cgo=%CGO_ENABLED%\r\nexit /b 0",
            r = record.display()
        )
    } else {
        format!(
            "echo \"goos=$GOOS goarch=$GOARCH cgo=$CGO_ENABLED\" > '{}'",
            record.display()
        )
    };
    let go = stand_in(dir.path(), "go", &body);
    let windows = LocalswimTarget {
        goos: "windows",
        goarch: "amd64",
        file_name: "localswim-windows-amd64.exe",
    };
    for (target, want) in [
        (
            target_of(&agentspace_platforms::LINUX_AMD64),
            "goos=linux goarch=amd64 cgo=0",
        ),
        (windows, "goos=windows goarch=amd64 cgo=0"),
        (arm64(), "goos=linux goarch=arm64 cgo=0"),
    ] {
        let out = dir.path().join(target.file_name);
        let status =
            run(build_command(Command::new(&go), &checkout, &out, &target).stdout(Stdio::null()));
        assert!(status.success());
        let got = std::fs::read_to_string(&record).unwrap();
        assert_eq!(got.trim_end(), want);
    }
}
