//! `sync`'s localswim build (docs/operator.md, sync, step 7; gap FB-14).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **The build MUST be exactly `go build -trimpath "-ldflags=-s -w" -o <out> ./cmd/localswim`**, run in the
//!   localswim checkout with `GOOS=<os>`, `GOARCH=<arch>` and `CGO_ENABLED=0`, the host's
//!   platform's `GOOS` and `GOARCH` from the seam's sync row (`linux` and `arm64` on
//!   `linux/arm64`, as before v0.12; D94), `<out>` the output file's full path, and no other flag
//!   (architect, 2026-11-19, FB-14). `-s -w` leaves the symbols and the debug tables out, about a third of
//!   the file, which every host is sent (#0647).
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
    #[cfg(unix)]
    let has_execute_bit = {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    };
    #[cfg(not(unix))]
    let has_execute_bit = true;
    meta.is_file() && has_execute_bit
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
        .arg("-ldflags=-s -w")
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

    /// A file in `dir` that the system can run, as far as its name and its mode say. Nothing starts it.
    fn runnable(dir: &Path) -> PathBuf {
        let path = dir.join(if cfg!(windows) { "go.cmd" } else { "go" });
        std::fs::write(&path, "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        path
    }

    /// The tests of the build itself start a stand-in `go`, so they are in `tests/go_build.rs`, a binary of
    /// their own (D162 R2, #0595).
    #[test]
    fn go_is_found_on_path_only_as_a_runnable_file() {
        let dir = tempfile::tempdir().unwrap();
        let empty = dir.path().join("empty");
        let with_go = dir.path().join("bin");
        std::fs::create_dir_all(&empty).unwrap();
        std::fs::create_dir_all(&with_go).unwrap();
        // A folder named like go is not go.
        std::fs::create_dir_all(empty.join(if cfg!(windows) { "go.exe" } else { "go" })).unwrap();
        let go = runnable(&with_go);
        let path = std::env::join_paths([&empty, &with_go]).unwrap();
        assert_eq!(find_on_path(Some(path)), Some(go));
        let only_empty = std::env::join_paths([&empty]).unwrap();
        assert_eq!(find_on_path(Some(only_empty)), None);
        assert_eq!(find_on_path(None), None);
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
