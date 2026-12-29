//! `end_or_leave` ends a child that runs, waits for its end, and does not mind one that has ended.

use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// A program that runs for a minute by itself.
fn waits() -> Child {
    let mut command = if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").expect("SystemRoot");
        let ping = std::path::Path::new(&root)
            .join("System32")
            .join("ping.exe");
        let mut command = Command::new(ping);
        command.args(["-n", "60", "127.0.0.1"]);
        command
    } else {
        let mut command = Command::new("sleep");
        command.arg("60");
        command
    };
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

#[test]
fn a_child_that_runs_is_ended_and_has_ended_when_it_returns() {
    let mut child = waits();
    let began = Instant::now();
    agentspace_run::end_or_leave(&mut child);
    let ended = child.try_wait().unwrap();
    assert!(ended.is_some_and(|status| !status.success()));
    assert!(began.elapsed() < Duration::from_secs(5));
    // Once more, on one that has ended.
    agentspace_run::end_or_leave(&mut child);
    assert_eq!(child.try_wait().unwrap(), ended);
}
