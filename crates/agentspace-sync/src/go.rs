//! `sync`'s localswim build (docs/operator.md, sync, step 7; gap FB-14).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **The build MUST be exactly `go build -trimpath -o <out> ./cmd/localswim`**, run in the
//!   localswim checkout with `GOOS=<os>`, `GOARCH=<arch>` and `CGO_ENABLED=0`, the host's
//!   platform's `GOOS` and `GOARCH` from the seam's sync row (`linux` and `arm64` on
//!   `linux/arm64`, as before v0.12; D94), `<out>` the output file's full path, and no other flag
//!   (architect, 2026-11-19, FB-14).
//! - **Those three variables are set on the build's own environment alone**, so nothing else the
//!   operator starts sees them (operator.md, Environment variables).
//! - **The build's environment goes through `agentspace-run`'s [`prepare_child_env`]**: every
//!   `*_POSIX_FD_STATE` variable removed and `AGENTSPACE_NESTED=1` (architect's ruling,
//!   2026-11-19).
//! - **Its output passes through** to the operator's stdout and stderr as `go` writes it, and it
//!   gets a closed stdin (operator.md, Streams).
//! - **`go` runs with execution-speed throttling off** (D161 P1): `build` calls
//!   `agentspace_run::unthrottle_child` right after the spawn, before it waits.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use agentspace_operator_api::LocalswimTarget;
use agentspace_run::prepare_child_env;

/// The localswim checkout the CLI is built from: localswim's, fixed by operator.md.
pub(crate) const LOCALSWIM_CHECKOUT: &str = r"C:\Projects\localswim";

/// `go` on `PATH` (operator.md, Programs it starts), as `path` is that variable's value: the first
/// folder that holds a file the system can run under one of `go`'s names.
///
/// The pinned `sync` reads `PATH` through a lookup over the process's environment, as the AWS
/// CLI's fallback is found, and reads nothing else of the environment (operator.md, The test seam,
/// "Not covered"; Environment variables, the `PATH` row).
pub(crate) fn find_on_path(path: Option<OsString>) -> Option<PathBuf> {
    find_program_on_path(path, "go")
}

/// `git` on `PATH`, found as `go` is (D162 Q3): the first folder that holds a file the system can
/// run under one of `git`'s names. The fingerprint's `localswim` part reads the checkout's commit
/// and its changes with it.
pub(crate) fn find_git_on_path(path: Option<OsString>) -> Option<PathBuf> {
    find_program_on_path(path, "git")
}

/// The program `stem` on `path`, the value of `PATH`: on Windows `<stem>.exe`, `<stem>.cmd` or
/// `<stem>.bat`, and elsewhere `<stem>`, in the first folder that holds a runnable file of one of
/// those names.
fn find_program_on_path(path: Option<OsString>, stem: &str) -> Option<PathBuf> {
    let path = path?;
    let names: Vec<String> = if cfg!(windows) {
        ["exe", "cmd", "bat"]
            .iter()
            .map(|ext| format!("{stem}.{ext}"))
            .collect()
    } else {
        vec![stem.to_string()]
    };
    std::env::split_paths(&path)
        .filter(|dir| !dir.as_os_str().is_empty())
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|candidate| is_runnable_file(candidate))
}

fn is_runnable_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    true
}

/// FB-14's build, made from `cmd` (a [`Command`] for `go`), for `target`'s `GOOS` and `GOARCH`: its
/// arguments, working folder, environment and streams.
pub(crate) fn build_command(
    mut cmd: Command,
    checkout: &Path,
    out: &Path,
    target: &LocalswimTarget,
) -> Command {
    cmd.arg("build")
        .arg("-trimpath")
        .arg("-o")
        .arg(out)
        .arg("./cmd/localswim")
        .current_dir(checkout)
        .env("GOOS", target.goos)
        .env("GOARCH", target.goarch)
        .env("CGO_ENABLED", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    prepare_child_env(&mut cmd);
    cmd
}

/// Runs the build with `go` for `target`. True when it started and exited 0.
pub(crate) fn build(go: &Path, checkout: &Path, out: &Path, target: &LocalswimTarget) -> bool {
    build_command(Command::new(go), checkout, out, target)
        .spawn()
        .and_then(|mut child| {
            // Right after the spawn, before the wait (D161 P1).
            agentspace_run::unthrottle_child(&child);
            child.wait()
        })
        .is_ok_and(|status| status.success())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Scratch, exit_stand_in};
    use agentspace_operator_api::HostPlatform;
    use std::process::ExitStatus;

    /// Runs the stand-in `go`. On Windows, one plain `status`, as before.
    #[cfg(not(unix))]
    fn status_of_stand_in(command: &mut Command) -> ExitStatus {
        command.status().unwrap()
    }

    /// Runs the stand-in `go`, retrying while the exec fails with ETXTBSY (raw OS error 26).
    ///
    /// The race: `fs::write` holds the stand-in open for writing while it fills it, and a test on
    /// another thread that forks in that window gives its child a duplicate of that write
    /// descriptor, which the child keeps until its own exec closes it. While any process holds the
    /// stand-in open for writing, Linux refuses to exec it with ETXTBSY, so the run here can fail
    /// for a moment after the write is closed. That is a flake of the test harness, not a finding;
    /// it passes within a few milliseconds, so the run is retried, at most 50 times, 10 ms apart.
    #[cfg(unix)]
    fn status_of_stand_in(command: &mut Command) -> ExitStatus {
        use std::time::Duration;

        const ETXTBSY: i32 = 26;
        let mut tries = 0;
        loop {
            match command.status() {
                Ok(status) => return status,
                Err(e) if e.raw_os_error() == Some(ETXTBSY) && tries < 49 => {
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => panic!("The stand-in runs: {e:?}"),
            }
        }
    }

    /// The localswim target of `platform`'s sync row.
    fn target_of(platform: &dyn HostPlatform) -> LocalswimTarget {
        platform.sync_plan().unwrap().localswim
    }

    /// `linux/arm64`'s target, every host's before v0.12.
    fn arm64() -> LocalswimTarget {
        target_of(&agentspace_platforms::LINUX_ARM64)
    }

    #[test]
    fn go_is_found_on_path_only_as_a_runnable_file() {
        let dir = Scratch::new("go-path");
        let empty = dir.path().join("empty");
        let with_go = dir.path().join("bin");
        std::fs::create_dir_all(&empty).unwrap();
        std::fs::create_dir_all(&with_go).unwrap();
        // A folder named like go is not go.
        std::fs::create_dir_all(empty.join(if cfg!(windows) { "go.exe" } else { "go" })).unwrap();
        let go = exit_stand_in(&with_go, "go", 0);
        let path = std::env::join_paths([&empty, &with_go]).unwrap();
        assert_eq!(find_on_path(Some(path)), Some(go));
        let only_empty = std::env::join_paths([&empty]).unwrap();
        assert_eq!(find_on_path(Some(only_empty)), None);
        assert_eq!(find_on_path(None), None);
    }

    /// FB-14's command line, folder and variables, and the environment rules: a `go` stand-in
    /// records what it saw. A `*_POSIX_FD_STATE` variable set on the command is gone.
    #[test]
    fn the_build_is_exactly_fb14s_with_the_operators_environment() {
        let dir = Scratch::new("go-build");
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
        let go = crate::tests::raw_stand_in(dir.path(), "go", &body);
        let out = dir.path().join("out").join("localswim-linux-arm64");
        let mut cmd = Command::new(&go);
        cmd.env("ABC_POSIX_FD_STATE", "x");
        let status =
            status_of_stand_in(build_command(cmd, &checkout, &out, &arm64()).stdout(Stdio::null()));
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
            format!("args=build -trimpath -o {} ./cmd/localswim", out.display())
        );
        assert_eq!(lines[2], "goos=linux goarch=arm64 cgo=0");
        assert_eq!(lines[3], "nested=1");
        assert_eq!(lines[4], "fd=unset");
    }

    #[test]
    fn a_failed_or_unstartable_build_is_false() {
        let dir = Scratch::new("go-fail");
        let go = exit_stand_in(dir.path(), "go", 3);
        assert!(!build(&go, dir.path(), &dir.path().join("o"), &arm64()));
        assert!(!build(
            &dir.path().join("missing"),
            dir.path(),
            &dir.path().join("o"),
            &arm64()
        ));
        let ok = exit_stand_in(dir.path(), "go2", 0);
        assert!(build(&ok, dir.path(), &dir.path().join("o"), &arm64()));
    }

    /// The build takes its target's `GOOS` and `GOARCH`, each host's own (D94): `linux/amd64`'s
    /// and `windows/amd64`'s, beside `linux/arm64`'s above. A stand-in `go` records them.
    #[test]
    fn the_build_takes_the_targets_goos_and_goarch() {
        let dir = Scratch::new("go-targets");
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
        let go = crate::tests::raw_stand_in(dir.path(), "go", &body);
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
            let status = status_of_stand_in(
                build_command(Command::new(&go), &checkout, &out, &target).stdout(Stdio::null()),
            );
            assert!(status.success());
            let got = std::fs::read_to_string(&record).unwrap();
            assert_eq!(got.trim_end(), want);
        }
    }
}

/// D161 P2 for `go build`: it is started here, not through `agentspace-run`, so its own start
/// MUST turn execution-speed throttling off right after the spawn (D161 P1). A runtime check
/// would need a stand-in `go` that reads its own throttling state and takes the build's
/// arguments, and no such program can be started here cheaply;
/// `agentspace-run`'s tests show the call itself working on a running child, so this checks
/// that the call follows the spawn.
#[cfg(test)]
mod start_shape {
    /// The markers that start test code. The first of them in a source ends the code the check
    /// reads.
    const TEST_MARKERS: [&str; 2] = ["#[cfg(test)]", "#[cfg(all(test"];

    /// `source`'s code: everything before the first of [`TEST_MARKERS`], or the whole source. The
    /// count of spawns and the scan for throttled starts MUST both read this, so that a spawn a
    /// marker hides is hidden from both, and the count then fails.
    fn code(source: &str) -> &str {
        let end = TEST_MARKERS
            .iter()
            .filter_map(|marker| source.find(marker))
            .min()
            .unwrap_or(source.len());
        &source[..end]
    }

    /// What the check finds wrong in `source`, empty when it passes: a count of `.spawn()` in its
    /// [`code`] other than exactly 1, which is how a spawn hidden behind a test marker above it
    /// shows (the scan alone would pass over it), and each start [`throttled_starts`] finds.
    fn start_shape_faults(source: &str) -> Vec<String> {
        let mut faults = Vec::new();
        let spawns = code(source).matches(".spawn()").count();
        if spawns != 1 {
            faults.push(format!(
                "{spawns} spawns before the first test marker, where 1 is expected: a start was \
                 added, or a test marker above the one start hides it; check each start"
            ));
        }
        faults.extend(
            throttled_starts(source)
                .into_iter()
                .map(|line| format!("A start left throttled: {}", line.trim())),
        );
        faults
    }

    /// The lines of `source`'s [`code`] that start a program without turning throttling off right
    /// after: a `.status()` or `.output()`, which waits before anything can be set, or a
    /// `.spawn()` with no `agentspace_run::unthrottle_child(` within the 4 lines after it. Pure, so
    /// that planted sources can show that it finds one.
    fn throttled_starts(source: &str) -> Vec<&str> {
        let lines: Vec<&str> = code(source).lines().collect();
        lines
            .iter()
            .enumerate()
            .filter(|(_, line)| !line.trim_start().starts_with("//"))
            .filter(|(i, line)| {
                if line.contains(".status()") || line.contains(".output()") {
                    return true;
                }
                line.contains(".spawn()")
                    && !lines[i + 1..(i + 5).min(lines.len())]
                        .iter()
                        .any(|after| after.contains("agentspace_run::unthrottle_child("))
            })
            .map(|(_, line)| *line)
            .collect()
    }

    #[test]
    fn the_build_has_throttling_turned_off_right_after_its_spawn() {
        assert_eq!(
            start_shape_faults(include_str!("go.rs")),
            Vec::<String>::new(),
            "The build is no longer the one start here, or is left throttled"
        );
    }

    #[test]
    fn a_test_marker_above_the_spawn_fails_the_check() {
        let spawn = "let Ok(mut child) = cmd.spawn() else {\n    return x;\n};\nagentspace_run::unthrottle_child(&child);\n";
        assert_eq!(start_shape_faults(spawn), Vec::<String>::new());
        for marker in ["#[cfg(test)]", "#[cfg(all(test, windows))]"] {
            let hidden = format!("{marker}\nfn helper() {{}}\n{spawn}");
            assert_eq!(
                throttled_starts(&hidden),
                Vec::<&str>::new(),
                "The scan alone passes over the hidden spawn: {hidden:?}"
            );
            assert_eq!(start_shape_faults(&hidden).len(), 1, "{hidden:?}");
        }
        let two = format!("{spawn}{spawn}");
        assert_eq!(start_shape_faults(&two).len(), 1, "{two:?}");
    }

    #[test]
    fn the_start_check_finds_planted_starts_left_throttled() {
        let missing = "let Ok(mut child) = cmd.spawn() else {\n    return x;\n};\nlet a = 1;\nlet b = 2;\nagentspace_run::unthrottle_child(&child);\n";
        assert_eq!(throttled_starts(missing).len(), 1);
        for planted in ["let s = cmd.status();\n", "let o = cmd.output();\n"] {
            assert_eq!(throttled_starts(planted).len(), 1, "{planted:?}");
        }
        let fine = "let Ok(mut child) = cmd.spawn() else {\n    return x;\n};\nagentspace_run::unthrottle_child(&child);\n// cmd.status()\nstd::thread::spawn(|| {});\n#[cfg(test)]\nmod tests { fn t() { c.status(); } }\n";
        assert_eq!(throttled_starts(fine), Vec::<&str>::new());
    }
}
