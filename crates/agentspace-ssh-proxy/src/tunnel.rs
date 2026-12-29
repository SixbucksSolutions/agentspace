//! The tunnel (docs/operator.md, The ProxyCommand, step 6; What a caller sees, The tunnel).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! The tunnel is the AWS CLI's `ssm start-session`, started with the ProxyCommand's own standard
//! input and output. It is the AWS CLI at its fixed path alone, with no fallback to `aws` on
//! `PATH` (B-33), or the one program `AGENTSPACE_AWS_CMD` names, taken whole. Its standard error
//! is withheld from the caller unless `AGENTSPACE_DIAGNOSTIC` is set.
//!
//! **The tunnel MUST have execution-speed throttling turned off right after its spawn**, before the
//! ProxyCommand waits for it, with `agentspace_run::unthrottle_child` (D161 P1).

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};

use agentspace_operator_api::{CallerFailure, Failure};

/// The tunnel's AWS CLI, at its fixed path (operator.md, The ProxyCommand, step 6).
pub const AWS_FIXED_PATH: &str = r"C:\Program Files\Amazon\AWSCLIV2\aws.exe";
/// The seam variable that names the AWS CLI (operator.md, The test seam).
pub const AWS_VAR: &str = "AGENTSPACE_AWS_CMD";
/// What a tunnel that exits non-zero gets (operator.md, What a caller sees, The tunnel).
pub const CONNECTION_FAILED: &str = "agentspace: The connection to the host failed. Set AGENTSPACE_DIAGNOSTIC=1 and connect again to see why.";

/// The program that runs the tunnel, and the line its failing to start gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tunnel {
    pub program: PathBuf,
    cannot_start: String,
}

fn could_not_reach(message: String) -> Failure {
    Failure {
        message,
        caller: CallerFailure::CouldNotReach,
    }
}

/// Whether `path` is a file the system can run: a file on Windows, one with an execute bit
/// elsewhere.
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

/// Finds the tunnel's program. `seam` is the value of `AGENTSPACE_AWS_CMD`, read once as the
/// program started.
///
/// - **Unset, empty or only whitespace** is the AWS CLI's fixed path. When that file is missing
///   the tunnel fails, with no fallback.
/// - **Any other value is one path, taken whole**, resolved against the working folder and never
///   looked up on `PATH`. A value that names nothing runnable fails, and MUST NOT fall back to
///   the default.
///
/// Every failure is the "Could not reach the host" line to a caller.
pub fn resolve(seam: Option<&OsStr>) -> Result<Tunnel, Failure> {
    match seam.filter(|v| !v.to_string_lossy().trim().is_empty()) {
        Some(value) => {
            let message = format!(
                "agentspace: {AWS_VAR} names {}, which cannot be run.",
                value.to_string_lossy()
            );
            let path = std::path::absolute(Path::new(value))
                .map_err(|_| could_not_reach(message.clone()))?;
            if !is_runnable_file(&path) {
                return Err(could_not_reach(message));
            }
            Ok(Tunnel {
                program: path,
                cannot_start: message,
            })
        }
        None => {
            let path = PathBuf::from(AWS_FIXED_PATH);
            if !path.is_file() {
                return Err(could_not_reach(format!(
                    "agentspace: {AWS_FIXED_PATH} is missing."
                )));
            }
            Ok(Tunnel {
                cannot_start: format!("agentspace: Could not run {AWS_FIXED_PATH}."),
                program: path,
            })
        }
    }
}

/// The tunnel's arguments, in the order operator.md gives them. `region` is the host's, its
/// record's (D183 R2).
pub fn arguments(region: &str, instance_id: &str) -> Vec<String> {
    [
        "ssm",
        "start-session",
        "--region",
        region,
        "--target",
        instance_id,
        "--document-name",
        "AWS-StartSSHSession",
        "--parameters",
        "portNumber=22",
    ]
    .map(String::from)
    .to_vec()
}

/// Whether an argument holds only letters, digits, `-`, `.` and `=`, which nothing needs quoted.
#[cfg_attr(
    not(windows),
    expect(
        dead_code,
        reason = "Only Windows asks it: elsewhere no argument is quoted"
    )
)]
fn is_plain(argument: &str) -> bool {
    !argument.is_empty()
        && argument
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'='))
}

/// Adds the tunnel's arguments exactly as they are written. On Windows, `Command` quotes an
/// argument that holds `=` when the program is a `.cmd` stand-in, so that the stand-in would see
/// `"portNumber=22"` where the real AWS CLI sees `portNumber=22`. A plain argument is passed raw,
/// so a stand-in is started exactly as the real program would be (operator.md, The test seam);
/// any other argument is passed with the usual quoting.
fn add_arguments(cmd: &mut Command, arguments: Vec<String>) {
    for argument in arguments {
        #[cfg(windows)]
        if is_plain(&argument) {
            use std::os::windows::process::CommandExt;
            cmd.raw_arg(&argument);
            continue;
        }
        cmd.arg(argument);
    }
}

/// Gives `cmd` the tunnel's arguments, `--region <region>` the host's, `PATH` and standard streams.
///
/// - `PATH` is `path`, the two folders first (step 2), set on the command itself so that the
///   tunnel's AWS CLI finds Session Manager's plugin whatever the system.
/// - The environment then goes through `agentspace-run`'s function: every `*_POSIX_FD_STATE`
///   variable removed and `AGENTSPACE_NESTED` set to `1`.
/// - Standard input and output are the ProxyCommand's own. Standard error is the ProxyCommand's
///   only when `diagnostic`, and is otherwise discarded: what the AWS CLI and Session Manager's
///   plugin write there is backend text.
pub fn prepare(cmd: &mut Command, region: &str, instance_id: &str, path: &OsStr, diagnostic: bool) {
    add_arguments(cmd, arguments(region, instance_id));
    cmd.env("PATH", path);
    agentspace_run::prepare_child_env(cmd);
    cmd.stdin(Stdio::inherit()).stdout(Stdio::inherit());
    cmd.stderr(if diagnostic {
        Stdio::inherit()
    } else {
        Stdio::null()
    });
}

fn exit_code(status: ExitStatus) -> i32 {
    if let Some(code) = status.code() {
        return code;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return 128 + signal;
        }
    }
    1
}

/// Runs the tunnel to its end and returns its exit code. A tunnel that cannot be started is the
/// "Could not reach the host" failure. The session is started in `region`, the host's (D183 R2).
pub fn run(
    tunnel: &Tunnel,
    region: &str,
    instance_id: &str,
    path: &OsString,
    diagnostic: bool,
) -> Result<i32, Failure> {
    let mut cmd = Command::new(&tunnel.program);
    prepare(&mut cmd, region, instance_id, path, diagnostic);
    let ended = cmd.spawn().and_then(|mut child| {
        // Right after the spawn, before the wait (D161 P1).
        agentspace_run::unthrottle_child(&child);
        child.wait()
    });
    match ended {
        Ok(status) => Ok(exit_code(status)),
        Err(_) => Err(could_not_reach(tunnel.cannot_start.clone())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arguments_are_operator_mds_line() {
        assert_eq!(
            arguments(
                agentspace_operator_api::DEFAULT_REGION,
                "i-1234567890abcdef0"
            )
            .join(" "),
            "ssm start-session --region us-east-2 --target i-1234567890abcdef0 --document-name AWS-StartSSHSession --parameters portNumber=22"
        );
        // A host in another region is reached in it (D183 R2).
        assert_eq!(
            arguments("eu-west-3", "i-1234567890abcdef0").join(" "),
            "ssm start-session --region eu-west-3 --target i-1234567890abcdef0 --document-name AWS-StartSSHSession --parameters portNumber=22"
        );
    }

    #[test]
    fn a_seam_value_that_names_nothing_runnable_never_falls_back() {
        let missing = std::env::temp_dir().join("agentspace-ssh-proxy-no-such-aws");
        let failure = resolve(Some(missing.as_os_str())).unwrap_err();
        assert_eq!(failure.caller, CallerFailure::CouldNotReach);
        assert_eq!(
            failure.message,
            format!(
                "agentspace: {AWS_VAR} names {}, which cannot be run.",
                missing.display()
            )
        );
        // A folder is not a program either.
        let folder = std::env::temp_dir();
        assert!(resolve(Some(folder.as_os_str())).is_err());
    }

    #[test]
    fn a_blank_seam_value_means_the_fixed_path() {
        for blank in ["", "   ", "\t "] {
            let result = resolve(Some(OsStr::new(blank)));
            match result {
                Ok(tunnel) => assert_eq!(tunnel.program, PathBuf::from(AWS_FIXED_PATH)),
                Err(failure) => assert_eq!(
                    failure.message,
                    format!("agentspace: {AWS_FIXED_PATH} is missing.")
                ),
            }
        }
        let by_default = resolve(None);
        let by_blank = resolve(Some(OsStr::new(" ")));
        assert_eq!(by_default, by_blank);
    }

    #[test]
    fn a_missing_fixed_path_has_no_fallback_to_path() {
        // The fixed file is not on a Linux box, and on a laptop with the AWS CLI the failure
        // cannot be reached, so only the shape of the failure is checked.
        if let Err(failure) = resolve(None) {
            assert!(failure.message.ends_with("is missing."));
            assert_eq!(failure.caller, CallerFailure::CouldNotReach);
        }
    }

    // A stand-in that writes what it sees to the file named by its first argument's folder.
    fn throwaway(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "agentspace-ssh-proxy-tunnel-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(windows)]
    fn stand_in(dir: &Path) -> PathBuf {
        let path = dir.join("tunnel.cmd");
        let out = dir.join("seen.txt");
        let body = format!(
            "@echo off\r\necho [%AGENTSPACE_NESTED%]>\"{out}\"\r\necho [%C28F_POSIX_FD_STATE%]>>\"{out}\"\r\necho %PATH%>>\"{out}\"\r\necho %*>>\"{out}\"\r\nexit /b 5\r\n",
            out = out.display()
        );
        std::fs::write(&path, body).unwrap();
        path
    }

    #[cfg(unix)]
    fn stand_in(dir: &Path) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("tunnel.sh");
        let out = dir.join("seen.txt");
        let body = format!(
            "#!/bin/sh\necho \"[$AGENTSPACE_NESTED]\" > '{out}'\necho \"[$C28F_POSIX_FD_STATE]\" >> '{out}'\necho \"$PATH\" >> '{out}'\necho \"$@\" >> '{out}'\nexit 5\n",
            out = out.display()
        );
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    /// A command for the stand-in, with the throwaway home every started program gets in a test,
    /// prepared as the tunnel is.
    fn prepared(program: &Path, home: &Path, diagnostic: bool) -> Command {
        let mut cmd = Command::new(program);
        for name in ["USERPROFILE", "HOME", "LOCALAPPDATA", "APPDATA"] {
            cmd.env(name, home);
        }
        cmd.current_dir(home);
        // A variable set on the command, as an inherited one would be, MUST be removed.
        cmd.env("C28F_POSIX_FD_STATE", "leaked");
        prepare(
            &mut cmd,
            agentspace_operator_api::DEFAULT_REGION,
            "i-1234567890abcdef0",
            OsStr::new("first;second;"),
            diagnostic,
        );
        cmd
    }

    #[test]
    fn a_started_tunnel_sees_nested_set_and_no_posix_fd_state() {
        let dir = throwaway("env");
        let program = stand_in(&dir);
        let tunnel = resolve(Some(program.as_os_str())).unwrap();
        let status = prepared(&tunnel.program, &dir, true).status().unwrap();
        assert_eq!(exit_code(status), 5, "the tunnel's exit code is returned");
        let seen = std::fs::read_to_string(dir.join("seen.txt")).unwrap();
        let lines: Vec<&str> = seen.lines().map(str::trim).collect();
        // Values are compared, never printed (AGENTS.md).
        assert!(lines[0] == "[1]", "AGENTSPACE_NESTED is not 1");
        assert!(lines[1] == "[]", "a *_POSIX_FD_STATE variable was passed");
        assert!(
            lines[2].starts_with("first;second;"),
            "PATH is not the one given"
        );
        assert!(lines[3].contains("--target i-1234567890abcdef0"));
        // A stand-in sees the arguments as the real program would, none of them quoted.
        assert!(
            lines[3].ends_with("--parameters portNumber=22"),
            "{}",
            lines[3]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_tunnel_that_cannot_be_started_is_could_not_reach() {
        let dir = throwaway("nostart");
        let tunnel = Tunnel {
            program: dir.join("gone.exe"),
            cannot_start: "agentspace: Could not run the tunnel.".to_string(),
        };
        let failure = run(
            &tunnel,
            agentspace_operator_api::DEFAULT_REGION,
            "i-1234567890abcdef0",
            &OsString::from("x"),
            false,
        )
        .unwrap_err();
        assert_eq!(failure.caller, CallerFailure::CouldNotReach);
        assert_eq!(failure.message, "agentspace: Could not run the tunnel.");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// D161 P2 for the tunnel: it is started here, not through `agentspace-run`, so its own start
/// MUST turn execution-speed throttling off right after the spawn (D161 P1). A runtime check
/// would need a stand-in AWS CLI that reads its own throttling state and takes the tunnel's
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
    fn the_tunnel_has_throttling_turned_off_right_after_its_spawn() {
        assert_eq!(
            start_shape_faults(include_str!("tunnel.rs")),
            Vec::<String>::new(),
            "The tunnel is no longer the one start here, or is left throttled"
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
