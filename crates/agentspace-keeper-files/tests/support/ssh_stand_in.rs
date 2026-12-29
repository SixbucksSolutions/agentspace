//! TEST-ONLY stand-in for a ProxyCommand whose far end never speaks, and for the programs such a
//! ProxyCommand starts (tests/real_ssh.rs; D189). It MUST NOT be installed or shipped.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! `agentspace-keeper-files-ssh-stand-in <role> <token>`, with `AGENTSPACE_SSH_STAND_IN_DIR` naming
//! the test's folder. The token is the test's own random text: it is there to be found on the
//! command line, so that the test can tell its own processes from any other.
//!
//! | Role | What it does |
//! |---|---|
//! | `proxy` | Starts nothing, and never reads its input. |
//! | `proxy-with-children` | The same, after it has started one `deaf` and one `reader`, each on its own input and output. |
//! | `deaf` | Never reads its input. |
//! | `reader` | Reads its input until it ends, and then ends. |
//!
//! - **It MUST write nothing to its output**: that silence is what the test is about.
//! - **Each process writes its ID** to `<folder>/<role>.pid`, whole, through a rename, and `proxy`
//!   names both roles of the ProxyCommand.
//! - **Every process ends itself** once the test's folder is gone, and 60 seconds after its start at
//!   most, so that nothing outlives a test that was killed.

#![forbid(unsafe_code)]
#![expect(
    clippy::exit,
    reason = "It is a program of the tests, and its watching thread has to end the whole of it"
)]

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio, exit};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};

const DIR: &str = "AGENTSPACE_SSH_STAND_IN_DIR";
const LIFETIME: Duration = Duration::from_secs(60);

/// Writes this process's ID to `<dir>/<name>.pid`, whole or not at all.
fn note(dir: &Path, name: &str) -> std::io::Result<()> {
    let part = dir.join(format!("{name}.part"));
    std::fs::write(&part, std::process::id().to_string())?;
    std::fs::rename(part, dir.join(format!("{name}.pid")))
}

/// Waits until the test's folder is gone or this process's time is up, and ends the process.
fn wait_and_end(dir: &Path, since: Instant) -> ! {
    while dir.is_dir() && since.elapsed() < LIFETIME {
        sleep(Duration::from_millis(100));
    }
    exit(0)
}

fn main() {
    let since = Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [role, token] = args.as_slice() else {
        exit(2)
    };
    let Some(dir) = std::env::var_os(DIR).map(PathBuf::from) else {
        exit(2)
    };
    let limit = dir.clone();
    spawn(move || wait_and_end(&limit, since));

    let name = match role.as_str() {
        "proxy" | "proxy-with-children" => "proxy",
        "deaf" => "deaf",
        "reader" => "reader",
        _ => exit(2),
    };
    if note(&dir, name).is_err() {
        exit(3);
    }
    if role == "proxy-with-children" {
        for child in ["deaf", "reader"] {
            let started = std::env::current_exe().and_then(|exe| {
                Command::new(exe)
                    .args([child, token])
                    .stdin(Stdio::inherit())
                    .stdout(Stdio::inherit())
                    .stderr(Stdio::null())
                    .spawn()
            });
            if started.is_err() {
                exit(4);
            }
        }
    }
    if role == "reader" {
        let mut input = std::io::stdin().lock();
        let mut buffer = [0u8; 1024];
        while matches!(input.read(&mut buffer), Ok(n) if n > 0) {}
        exit(0);
    }
    wait_and_end(&dir, since)
}
