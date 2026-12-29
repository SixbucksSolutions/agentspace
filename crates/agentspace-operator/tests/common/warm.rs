//! One untimed start of a fresh copy of the operator, before any test times a run of it.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! **Why.** Windows' first start of a new executable at a new path can cost seconds before `main()`
//! runs. Found in v1.2-T04, 2026-12-05, step (j) of PR #232's Windows check: the first start of a
//! new copy of the operator took 4.74 s, and the next start of the same copy 0.02 s. A test that
//! copies the operator and then times a run of the copy measured that cost, not the operator's.
//!
//! **The rule.** Every copy of the operator a test makes MUST be passed to [`warm`] right after
//! the copy, before anything else runs it. Every bound that times the operator MUST NOT include
//! the warm start: [`warm`] runs before the timed run begins, and its output and exit code are
//! ignored.
//!
//! **Isolation.** The warm start gets a cleared environment plus the variables its caller names,
//! which MUST be the test's throwaway `USERPROFILE`, `HOME`, `TEMP`, `TMP` and `SystemRoot`, as
//! its timed runs get them. Its streams are null, so nothing it says is shown.
#![allow(
    dead_code,
    reason = "A program that never has the operator started through the rig does not call it"
)]

use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The longest the warm start may run before it is ended. `--help` returns at once on a warm
/// copy, so this only bounds a start that hangs; the timed run that follows still judges it.
const WARM_LIMIT: Duration = Duration::from_secs(60);

/// Runs `program --help` once from the program's own folder, with a cleared environment plus
/// `env`, and waits for it to exit (or ends it after [`WARM_LIMIT`]). Its output and exit code
/// are ignored.
pub fn warm(program: &Path, env: &[(&str, &OsStr)]) {
    let mut c = Command::new(program);
    c.arg("--help")
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(folder) = program.parent() {
        c.current_dir(folder);
    }
    for (name, value) in env {
        c.env(name, value);
    }
    let Ok(mut child) = c.spawn() else {
        return;
    };
    let began = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => return,
            Ok(None) if began.elapsed() >= WARM_LIMIT => {
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
}
