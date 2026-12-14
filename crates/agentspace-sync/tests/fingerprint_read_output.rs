//! The fingerprint's program reader, `read_output`, starting real programs (D162 Q3; E1.06-T02-S01,
//! #0443): a program's output is given only when it started and exited 0.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **This test MUST stay in a binary of its own, and MUST be its only test** (D162 R2). It forks
//!   child processes, and a child forked in the library's test binary holds a duplicate of every
//!   descriptor open in it, another test's held `provision.lock` included, until the child's exec,
//!   so a test that releases its lock and takes it again reads it held (#0402, #0447). Alone in its
//!   own process, no other test's lock is open when it forks, and no other thread forks while it
//!   writes its stand-ins, so they are written in this process and need no `cp`.
//! - **Every stand-in is a script of its own in a throwaway folder**, run through the operator's own
//!   reader, which starts it as the operator starts `git` and `go`. No real `git` or `go` is run.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use agentspace_sync::{ProgramRun, read_output};

/// A stand-in `name` in `dir` whose body is `body`: `name.cmd` on Windows, and on Unix `name`, a
/// `/bin/sh` script with its mode set to run.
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

/// The output as text with one line end, `\n` or `\r\n`, taken off.
fn text(out: &[u8]) -> String {
    let text = String::from_utf8_lossy(out).into_owned();
    text.strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(&text)
        .to_string()
}

#[test]
fn a_program_s_output_is_given_only_when_it_exits_0() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let (says, fails, names) = if cfg!(windows) {
        (
            stand_in(&bin, "says", "@echo hello\r\n"),
            stand_in(&bin, "fails", "@echo hello\r\n@exit /b 3\r\n"),
            stand_in(&bin, "names", "@echo %GIT_CEILING_DIRECTORIES%\r\n"),
        )
    } else {
        (
            stand_in(&bin, "says", "echo hello"),
            stand_in(&bin, "fails", "echo hello\nexit 3"),
            stand_in(&bin, "names", "echo \"$GIT_CEILING_DIRECTORIES\""),
        )
    };
    let run = |program: PathBuf, env: Vec<(String, OsString)>| ProgramRun {
        program,
        args: vec!["version".into()],
        dir: dir.path().to_path_buf(),
        env,
    };
    let out = read_output(&run(says, Vec::new())).unwrap();
    assert_eq!(text(&out), "hello");
    // An exit that is not 0, and a program that does not start, give nothing.
    assert_eq!(read_output(&run(fails, Vec::new())), None);
    assert_eq!(read_output(&run(bin.join("missing"), Vec::new())), None);
    // The variables it is given reach the program.
    let out = read_output(&run(
        names,
        vec![(
            "GIT_CEILING_DIRECTORIES".to_string(),
            "ceiling-folder".into(),
        )],
    ))
    .unwrap();
    assert_eq!(text(&out), "ceiling-folder");
}
